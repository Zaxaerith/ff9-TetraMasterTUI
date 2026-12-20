// SPDX-License-Identifier: GPL-3.0-only
//! Modal dialogs (`app/modals.rs`, Contract 5):
//! - Pause menu, Help modal, Exit Match / Quit App / Reset Save explicit confirmations
//! - Local 2P anti-peek privacy curtain
//! - Notice dialog for Wave R2 upcoming modes or engine warnings

use crate::data::{Locale, pick4};
use crate::input::PromptGlyphs;
use crate::theme::ThemePalette;
use crate::widgets::button_bar::{ButtonOrientation, ButtonSpec, HitRect, render_button_bar};
use crate::widgets::{centered_rect, draw_centered_text, draw_text_clipped, render_ff9_panel};
use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
};
use tmt_core::Owner;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActiveModal {
    PauseMenu {
        cursor: usize,
    },
    Help,
    ConfirmExitMatch {
        cursor: usize,
    },
    ConfirmQuitApp {
        cursor: usize,
    },
    ConfirmResetSave {
        cursor: usize,
    },
    ConfirmResetCareer {
        cursor: usize,
    },
    Local2PCurtain {
        next_owner: Owner,
    },
    Notice {
        title: String,
        message: String,
    },
    ImportWorkshopCode {
        input: String,
        error: Option<String>,
    },
}

pub fn render_modal(
    frame: &mut Frame,
    area: Rect,
    modal: &ActiveModal,
    locale: Locale,
    theme: &ThemePalette,
    glyphs: &PromptGlyphs,
) -> Vec<HitRect> {
    match modal {
        ActiveModal::PauseMenu { cursor } => {
            let box_rect = centered_rect(area, 44, 15);
            let title = pick4(
                locale,
                "暂停菜单",
                "暫停選單",
                "Pause Menu",
                "ポーズメニュー",
            );
            let inner = render_ff9_panel(frame.buffer_mut(), box_rect, Some(title), true, theme);
            let btns = [
                ButtonSpec::new(
                    pick4(locale, "继续对局", "繼續對局", "Resume Match", "対戦に戻る"),
                    theme.ok,
                ),
                ButtonSpec::new(
                    pick4(
                        locale,
                        "查看规则与按键帮助",
                        "檢視規則與按鍵說明",
                        "Rules & Controls Help",
                        "ルールと操作一覧",
                    ),
                    theme.accent,
                ),
                ButtonSpec::new(
                    pick4(
                        locale,
                        "退出本场对局",
                        "退出本場對局",
                        "Exit Match",
                        "対戦を終了",
                    ),
                    theme.danger,
                ),
            ];
            render_button_bar(
                frame,
                inner,
                &btns,
                *cursor,
                true,
                ButtonOrientation::Vertical,
                1,
                theme,
                glyphs,
            )
        }
        ActiveModal::Help => {
            let box_rect = centered_rect(area, area.width.min(72), area.height.min(22));
            let title = pick4(
                locale,
                "四方大师规则与操作指南",
                "四方大師規則與操作指南",
                "Tetra Master Rules & Controls",
                "クアッドミスト ルールと操作",
            );
            let buf = frame.buffer_mut();
            let inner = render_ff9_panel(buf, box_rect, Some(title), true, theme);
            let lines = [
                pick4(
                    locale,
                    "• 卡面代码 PTDM：P=攻击 / T=类型(P物/M魔/X混/A袭) / D=物防 / M=魔防",
                    "• 卡面代碼 PTDM：P=攻擊 / T=類型(P物/M魔/X混/A襲) / D=物防 / M=魔防",
                    "• Card Code PTDM: P=ATK / T=Type(P/M/X/A) / D=PDEF / M=MDEF",
                    "• コード PTDM：P=攻撃 / T=タイプ(P/M/X/A) / D=物防 / M=魔防",
                ),
                pick4(
                    locale,
                    "• 单向箭头直夺：己方箭头指向敌卡无箭头边时，不经战斗直接翻面。",
                    "• 單向箭頭直奪：己方箭頭指向敵卡無箭頭邊時，不經戰鬥直接翻面。",
                    "• Uncontested Arrow: Pointing at an unguarded edge captures instantly.",
                    "• 無防備奪取：相手の矢印が無い辺へ矢印を向けると即座に奪取。",
                ),
                pick4(
                    locale,
                    "• 双向箭头对撞：触发 PS1 数值倒数战斗，胜者翻面并触发 1-hop Combo！",
                    "• 雙向箭頭對撞：觸發 PS1 數值倒數戰鬥，勝者翻面並觸發 1-hop Combo！",
                    "• Clashing Arrows: Triggers PS1 stat battle; winner flips + 1-hop Combo!",
                    "• 矢印衝突バトル：数値カウントダウン対決！勝者はコンボ連鎖！",
                ),
                pick4(
                    locale,
                    "• 战斗胜出有概率进化卡型：P/M → X (1/64)，X → A (1/128)。",
                    "• 戰鬥勝出有機率進化卡型：P/M → X (1/64)，X → A (1/128)。",
                    "• Battle victories may upgrade card type: P/M → X (1/64), X → A (1/128).",
                    "• バトル勝利でタイプ進化のチャンス：P/M → X (1/64), X → A (1/128)。",
                ),
                "",
                pick4(
                    locale,
                    "操作：[方向键/WASD/鼠标] 移动  [Enter/左键] 确认  [1-5] 速选手牌",
                    "操作：[方向鍵/WASD/滑鼠] 移動  [Enter/左鍵] 確認  [1-5] 速選手牌",
                    "Controls: [Arrows/WASD/Mouse] Move  [Enter/Click] Confirm  [1-5] Hand",
                    "操作：[矢印/WASD/マウス] 移動  [Enter/クリック] 決定  [1-5] 手札",
                ),
                pick4(
                    locale,
                    "快捷键：[I/Tab] 检视棋盘  [M] 像素/字符  [T] 切换 7 套主题  [G] 切换语言",
                    "快捷鍵：[I/Tab] 檢視棋盤  [M] 像素/字元  [T] 切換 7 套主題  [G] 切換語言",
                    "Shortcuts: [I/Tab] Inspect Board  [M] Pixel/Text  [T] 7 Themes  [G] Lang",
                    "ショートカット：[I/Tab] 盤面確認  [M] 表示切替  [T] 7テーマ  [G] 言語",
                ),
                pick4(
                    locale,
                    "热重载：[Ctrl+R] 热重载外部 .px 像素精灵  [Esc] 暂停/返回",
                    "熱重載：[Ctrl+R] 熱重載外部 .px 像素精靈  [Esc] 暫停/返回",
                    "Hot Reload: [Ctrl+R] Reload external .px sprites  [Esc] Pause / Back",
                    "リロード：[Ctrl+R] 外部 .px スプライト再読込  [Esc] ポーズ/戻る",
                ),
            ];
            for (i, line) in lines.iter().enumerate() {
                let y = inner.y + 1 + i as u16;
                if y + 3 >= inner.y + inner.height {
                    break;
                }
                draw_text_clipped(
                    buf,
                    inner,
                    inner.x + 1,
                    y,
                    line,
                    Style::default().fg(theme.text).bg(theme.panel_bg),
                );
            }
            let btn_rect = Rect::new(
                inner.x,
                inner.y + inner.height.saturating_sub(3),
                inner.width,
                3,
            );
            let btns = [ButtonSpec::new(
                pick4(
                    locale,
                    "[Esc] 关闭",
                    "[Esc] 關閉",
                    "[Esc] Close",
                    "[Esc] 閉じる",
                ),
                theme.accent,
            )];
            render_button_bar(
                frame,
                btn_rect,
                &btns,
                0,
                true,
                ButtonOrientation::Horizontal,
                2,
                theme,
                glyphs,
            )
        }
        ActiveModal::ConfirmExitMatch { cursor } => render_confirm_dialog(
            frame,
            area,
            pick4(
                locale,
                "确认退出当前对局？",
                "確認退出目前對局？",
                "Exit Current Match?",
                "現在の対戦を終了しますか？",
            ),
            pick4(
                locale,
                "当前 4×4 棋盘进度将不会保存。",
                "目前 4×4 棋盤進度將不會儲存。",
                "Current 4×4 match progress will be lost.",
                "現在の対戦進行は失われます。",
            ),
            pick4(locale, "继续对局", "繼續對局", "Keep Playing", "続ける"),
            pick4(locale, "确认退出", "確認退出", "Exit Match", "終了する"),
            *cursor,
            theme,
            glyphs,
        ),
        ActiveModal::ConfirmQuitApp { cursor } => render_confirm_dialog(
            frame,
            area,
            pick4(
                locale,
                "确认退出四方大师 TUI？",
                "確認退出四方大師 TUI？",
                "Quit Tetra Master TUI?",
                "Tetra Master TUI を終了しますか？",
            ),
            pick4(
                locale,
                "设置已自动原子保存。",
                "設定已自動原子儲存。",
                "Your settings are safely saved.",
                "設定は自動的に保存されています。",
            ),
            pick4(locale, "取消", "取消", "Cancel", "キャンセル"),
            pick4(locale, "退出程序", "退出程式", "Quit", "終了"),
            *cursor,
            theme,
            glyphs,
        ),
        ActiveModal::ConfirmResetSave { cursor } => render_confirm_dialog(
            frame,
            area,
            pick4(
                locale,
                "确认重置全部本地设置与存档？",
                "確認重設全部本地設定與存檔？",
                "Reset All Local Settings & Saves?",
                "ローカル設定とセーブを初期化しますか？",
            ),
            pick4(
                locale,
                "此操作不可撤销！所有偏好将恢复默认。",
                "此操作不可撤銷！所有偏好將恢復預設。",
                "This cannot be undone. All preferences will reset to defaults.",
                "この操作は取り消せません。すべての設定が初期化されます。",
            ),
            pick4(locale, "取消", "取消", "Cancel", "キャンセル"),
            pick4(locale, "确认重置", "確認重設", "Reset All", "初期化する"),
            *cursor,
            theme,
            glyphs,
        ),
        ActiveModal::ConfirmResetCareer { cursor } => render_confirm_dialog(
            frame,
            area,
            pick4(
                locale,
                "确认开启全新盖亚职业生涯？",
                "確認開啟全新蓋亞職業生涯？",
                "Start New / Reset Gaia Career?",
                "ガイア生涯を最初からやり直しますか？",
            ),
            pick4(
                locale,
                "当前 100 卡收藏、NPC 战绩与锦标赛进度将被清空。",
                "目前 100 卡收藏、NPC 戰績與錦標賽進度將被清空。",
                "Current inventory, NPC wins, and tournament progress will be cleared.",
                "現在の所持カード・戦績・大会記録はすべて初期化されます。",
            ),
            pick4(locale, "取消", "取消", "Cancel", "キャンセル"),
            pick4(
                locale,
                "确认重置生涯",
                "確認重設生涯",
                "Reset Career",
                "初期化する",
            ),
            *cursor,
            theme,
            glyphs,
        ),
        ActiveModal::Local2PCurtain { next_owner } => {
            let box_rect = centered_rect(area, area.width.min(58), 11);
            let title = pick4(
                locale,
                "本地双人 · 防偷看切换幕布",
                "本地雙人 · 防偷看切換幕布",
                "Local 2P — Pass-and-Play Curtain",
                "ローカル2P · 交代スクリーン",
            );
            let buf = frame.buffer_mut();
            let inner = render_ff9_panel(buf, box_rect, Some(title), true, theme);
            let (who, color) = match next_owner {
                Owner::Player => (
                    pick4(
                        locale,
                        "请交由 ■ 蓝方 (Player 1) 接管操作",
                        "請交由 ■ 藍方 (Player 1) 接管操作",
                        "Pass controls to ■ BLUE (Player 1)",
                        "■ 青 (Player 1) に操作を交代してください",
                    ),
                    theme.blue_accent,
                ),
                Owner::Opponent => (
                    pick4(
                        locale,
                        "请交由 ◆ 红方 (Player 2) 接管操作",
                        "請交由 ◆ 紅方 (Player 2) 接管操作",
                        "Pass controls to ◆ RED (Player 2)",
                        "◆ 赤 (Player 2) に操作を交代してください",
                    ),
                    theme.red_accent,
                ),
            };
            draw_centered_text(
                buf,
                inner,
                inner.y + 2,
                who,
                Style::default()
                    .fg(color)
                    .bg(theme.panel_bg)
                    .add_modifier(Modifier::BOLD),
            );
            let btn_rect = Rect::new(
                inner.x,
                inner.y + inner.height.saturating_sub(3),
                inner.width,
                3,
            );
            let btns = [ButtonSpec::new(
                pick4(
                    locale,
                    "[Enter] 我已就位，显示手牌",
                    "[Enter] 我已就位，顯示手牌",
                    "[Enter] Ready — Reveal Hand",
                    "[Enter] 準備完了・手札を表示",
                ),
                color,
            )];
            render_button_bar(
                frame,
                btn_rect,
                &btns,
                0,
                true,
                ButtonOrientation::Horizontal,
                2,
                theme,
                glyphs,
            )
        }
        ActiveModal::Notice { title, message } => {
            let box_rect = centered_rect(area, area.width.min(64), 12);
            let buf = frame.buffer_mut();
            let inner = render_ff9_panel(buf, box_rect, Some(title), true, theme);
            let wrapped =
                crate::widgets::wrap_text_width(message, inner.width.saturating_sub(2) as usize, 5);
            for (i, line) in wrapped.iter().enumerate() {
                draw_centered_text(
                    buf,
                    inner,
                    inner.y + 1 + i as u16,
                    line,
                    Style::default().fg(theme.text).bg(theme.panel_bg),
                );
            }
            let btn_rect = Rect::new(
                inner.x,
                inner.y + inner.height.saturating_sub(3),
                inner.width,
                3,
            );
            let btns = [ButtonSpec::new(
                pick4(
                    locale,
                    "[Enter] 知道了",
                    "[Enter] 知道了",
                    "[Enter] OK",
                    "[Enter] 了解",
                ),
                theme.accent,
            )];
            render_button_bar(
                frame,
                btn_rect,
                &btns,
                0,
                true,
                ButtonOrientation::Horizontal,
                2,
                theme,
                glyphs,
            )
        }
        ActiveModal::ImportWorkshopCode { input, error } => {
            let box_rect = centered_rect(area, area.width.min(68), 12);
            let title = pick4(
                locale,
                "导入残局分享码 (TMT-PUZZLE-1:...)",
                "匯入殘局分享碼 (TMT-PUZZLE-1:...)",
                "Import Workshop Code (TMT-PUZZLE-1:...)",
                "パズルコード読込 (TMT-PUZZLE-1:...)",
            );
            let buf = frame.buffer_mut();
            let inner = render_ff9_panel(buf, box_rect, Some(title), true, theme);
            draw_text_clipped(
                buf,
                inner,
                inner.x + 1,
                inner.y + 1,
                pick4(
                    locale,
                    "请粘贴或输入分享码，按 [Enter] 导入，[Backspace] 退格，[Esc] 取消：",
                    "請貼上或輸入分享碼，按 [Enter] 匯入，[Backspace] 退格，[Esc] 取消：",
                    "Paste or type code, press [Enter] to import, [Esc] to cancel:",
                    "コードを入力・貼付して [Enter] で読込（[Esc] でキャンセル）：",
                ),
                Style::default().fg(theme.text_dim).bg(theme.panel_bg),
            );
            let field_rect = Rect::new(inner.x + 1, inner.y + 3, inner.width.saturating_sub(2), 1);
            for x in field_rect.x..(field_rect.x + field_rect.width) {
                buf[(x, field_rect.y)]
                    .set_symbol(" ")
                    .set_style(Style::default().bg(theme.select_bg));
            }
            let max_chars = field_rect.width.saturating_sub(3) as usize;
            let tail: String = if input.chars().count() > max_chars {
                let skip = input.chars().count() - max_chars;
                format!("…{}", input.chars().skip(skip).collect::<String>())
            } else {
                input.clone()
            };
            draw_text_clipped(
                buf,
                field_rect,
                field_rect.x,
                field_rect.y,
                &format!("{tail}_"),
                Style::default()
                    .fg(theme.select_fg)
                    .bg(theme.select_bg)
                    .add_modifier(Modifier::BOLD),
            );
            if let Some(err) = error {
                draw_text_clipped(
                    buf,
                    inner,
                    inner.x + 1,
                    inner.y + 5,
                    &format!("! {err}"),
                    Style::default()
                        .fg(theme.danger)
                        .bg(theme.panel_bg)
                        .add_modifier(Modifier::BOLD),
                );
            }
            let btn_rect = Rect::new(
                inner.x,
                inner.y + inner.height.saturating_sub(3),
                inner.width,
                3,
            );
            let btns = [
                ButtonSpec::new(
                    pick4(
                        locale,
                        "[Enter] 导入",
                        "[Enter] 匯入",
                        "[Enter] Import",
                        "[Enter] 読込",
                    ),
                    theme.ok,
                ),
                ButtonSpec::new(
                    pick4(
                        locale,
                        "[Esc] 取消",
                        "[Esc] 取消",
                        "[Esc] Cancel",
                        "[Esc] 取消",
                    ),
                    theme.border,
                ),
            ];
            render_button_bar(
                frame,
                btn_rect,
                &btns,
                0,
                true,
                ButtonOrientation::Horizontal,
                2,
                theme,
                glyphs,
            )
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_confirm_dialog(
    frame: &mut Frame,
    area: Rect,
    title: &str,
    body: &str,
    cancel_label: &str,
    confirm_label: &str,
    cursor: usize,
    theme: &ThemePalette,
    glyphs: &PromptGlyphs,
) -> Vec<HitRect> {
    let box_rect = centered_rect(area, area.width.min(56), 10);
    let buf = frame.buffer_mut();
    let inner = render_ff9_panel(buf, box_rect, Some(title), true, theme);
    draw_centered_text(
        buf,
        inner,
        inner.y + 2,
        body,
        Style::default().fg(theme.text).bg(theme.panel_bg),
    );
    let btn_rect = Rect::new(
        inner.x,
        inner.y + inner.height.saturating_sub(3),
        inner.width,
        3,
    );
    let btns = [
        ButtonSpec::new(cancel_label, theme.border),
        ButtonSpec::new(confirm_label, theme.danger),
    ];
    render_button_bar(
        frame,
        btn_rect,
        &btns,
        cursor,
        true,
        ButtonOrientation::Horizontal,
        2,
        theme,
        glyphs,
    )
}
