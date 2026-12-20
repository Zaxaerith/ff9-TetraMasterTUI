// SPDX-License-Identifier: GPL-3.0-only
//! Wave R2A-Polish main navigation screens (`app/modes.rs`), upgraded to QBT v2.0.1 / TTT v1.4.0
//! gallery-grade visual craftsmanship:
//! - **Title Stage**: Centered unified antique-gold double-bordered royal stage (`min(124, W)`),
//!   engraved top rail (`╡ TETRA MASTER TUI · FFIX ╞` + clickable `[G]` Lang & `[T]` Theme pills),
//!   4-row solid halfblock gradient `TETRA MASTER` logo (3-row compact on 80×24) + `ui/title_crest.px`,
//!   restrained 30fps drifting ambient dust, golden-ratio split menu + `32×40` showcase + bottom `ButtonBar`.
//! - **Play Hub**: Top 3-row royal double-bordered status bar + 3-category horizontal `ButtonBar` tabs +
//!   left 42% 2-row high-density list (status glyph + title + right-aligned progress badge + subtitle) +
//!   right 58% twin mounted sub-panels (Upper: rules & visual progress bar; Lower: HD pixel preview +
//!   live top-5 strongest career cards) + bottom `ButtonBar`.
//! - **Quick Match Setup** & **System Settings**: Full two-column layouts with instant launch & live swatches.

use crate::app::career::CareerProfile;
use crate::data::{Data, Locale, pick4};
use crate::input::{AnimSpeed, GamepadPromptStyle, PromptGlyphs};
use crate::renderer::halfblock::{
    CardBackdrop, GraphicsMode, fill_backdrop, render_sprite_halfblock,
};
use crate::renderer::sprite_loader::Sprites;
use crate::storage::ProgressRecord;
use crate::theme::{ThemeId, ThemePalette};
use crate::widgets::button_bar::{ButtonOrientation, ButtonSpec, HitRect, render_button_bar};
use crate::widgets::card_detail::render_showcase_card;
use crate::widgets::{
    draw_centered_text, draw_row_with_right_badge, draw_text_clipped, format_progress_bar,
    render_ff9_panel, render_royal_panel,
};
use ratatui::{
    Frame,
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier, Style},
};
use tmt_ai::AiDifficulty;
use tmt_core::{Arrows, INVENTORY_CAP, Owner};
use unicode_width::UnicodeWidthStr;

/// 4-row solid halfblock `TETRA MASTER` logo (exact 62 display columns, width-1 safe glyphs).
const LOGO_4ROW: [&str; 4] = [
    "█████ ████ █████ ████ ▄███▄   █▄ ▄█ ▄███▄ ▄███ █████ ████ ████",
    "  █   █▄▄    █   █▄▄▀ █   █   █▀█▀█ █   █ ▀▄▄    █   █▄▄  █▄▄▀",
    "  █   █▀▀    █   █▀▀▄ █████   █   █ █████   ▀▀█  █   █▀▀  █▀▀▄",
    "  █   ████   █   █  █ █   █   █   █ █   █ ███▀   █   ████ █  █",
];

/// 3-row compact solid halfblock `TETRA MASTER` logo for `80×24` terminals (62 display columns).
const LOGO_3ROW: [&str; 3] = [
    "█████ ████ █████ ████ ▄███▄   █▄ ▄█ ▄███▄ ▄███ █████ ████ ████",
    "  █   ███    █   ███▀ █████   █▀█▀█ █████  ▀▀▄   █   ███  ███▀",
    "  █   ████   █   █  █ █   █   █   █ █   █ ███▀   █   ████ █  █",
];

/// 10 high-frequency direct Title Stage entries (aligned with TTT v1.4.0).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TitleMenuItem {
    Career,
    Tutorial,
    Puzzles,
    PlayHub,
    QuickMatch,
    Local2P,
    Binder,
    Gallery,
    Settings,
    Quit,
}

impl TitleMenuItem {
    pub const ALL: [TitleMenuItem; 10] = [
        TitleMenuItem::Career,
        TitleMenuItem::Tutorial,
        TitleMenuItem::Puzzles,
        TitleMenuItem::PlayHub,
        TitleMenuItem::QuickMatch,
        TitleMenuItem::Local2P,
        TitleMenuItem::Binder,
        TitleMenuItem::Gallery,
        TitleMenuItem::Settings,
        TitleMenuItem::Quit,
    ];

    pub fn label(self, locale: Locale, career: &CareerProfile, has_save: bool) -> String {
        match self {
            Self::Career => {
                if has_save || career.total_matches() > 0 {
                    pick4(
                        locale,
                        "继续盖亚生涯",
                        "繼續蓋亞生涯",
                        "Continue Gaia Career",
                        "ガイア生涯を続行",
                    )
                    .to_string()
                } else {
                    pick4(
                        locale,
                        "开启盖亚职业生涯",
                        "開啟蓋亞職業生涯",
                        "Start Gaia Career",
                        "ガイア生涯を開始",
                    )
                    .to_string()
                }
            }
            Self::Tutorial => pick4(
                locale,
                "互动规则教学  Tutorial",
                "互動規則教學  Tutorial",
                "Interactive Tutorial",
                "ルール講座  Tutorial",
            )
            .to_string(),
            Self::Puzzles => pick4(
                locale,
                "官方残局大厅  Puzzles",
                "官方殘局大廳  Puzzles",
                "16 Official Puzzles",
                "公式パズル 16問",
            )
            .to_string(),
            Self::PlayHub => pick4(
                locale,
                "模式总览大厅  Play Hub",
                "模式總覽大廳  Play Hub",
                "Play Hub (3 Categories)",
                "プレイハブ  Play Hub",
            )
            .to_string(),
            Self::QuickMatch => pick4(
                locale,
                "快速人机对局  Quick Match",
                "快速人機對局  Quick Match",
                "Quick Match (vs AI / TMI)",
                "クイック対戦  vs AI",
            )
            .to_string(),
            Self::Local2P => pick4(
                locale,
                "本地双人对战  Local 2P",
                "本地雙人對戰  Local 2P",
                "Local 2P Hotseat",
                "ローカル 2P 対戦",
            )
            .to_string(),
            Self::Binder => pick4(
                locale,
                "百卡收藏册    Binder",
                "百卡收藏冊    Binder",
                "100-Card Binder",
                "百カード図鑑  Binder",
            )
            .to_string(),
            Self::Gallery => pick4(
                locale,
                "像素美术画廊  Gallery",
                "像素美術畫廊  Gallery",
                "Pixel Gallery (.px v3)",
                "ピクセル画廊  Gallery",
            )
            .to_string(),
            Self::Settings => pick4(
                locale,
                "系统偏好设置  Settings",
                "系統偏好設定  Settings",
                "System Settings",
                "システム設定  Settings",
            )
            .to_string(),
            Self::Quit => pick4(
                locale,
                "退出游戏      Quit",
                "退出遊戲      Quit",
                "Quit",
                "終了          Quit",
            )
            .to_string(),
        }
    }

    pub fn right_badge(
        self,
        career: &CareerProfile,
        progress: &ProgressRecord,
        sprite_count: usize,
    ) -> String {
        match self {
            Self::Career => format!("{}/100", career.unique_species_count()),
            Self::Tutorial => format!(
                "{}/5",
                crate::app::tutorial::completed_lesson_count(progress)
            ),
            Self::Puzzles => format!("{}/16", progress.solved_puzzles.len()),
            Self::PlayHub => "14 Modes".into(),
            Self::QuickMatch => "4 AI".into(),
            Self::Local2P => "2P".into(),
            Self::Binder => format!("Lv.{:02}", career.collector_breakdown().level.rank_number),
            Self::Gallery => format!("{sprite_count} px"),
            Self::Settings => "7 Themes".into(),
            Self::Quit => String::new(),
        }
    }

    pub const fn status_glyph(self) -> &'static str {
        match self {
            Self::Career | Self::Puzzles | Self::Tutorial => "★",
            Self::PlayHub | Self::QuickMatch | Self::Local2P => "▶",
            Self::Binder | Self::Gallery | Self::Settings => "●",
            Self::Quit => "·",
        }
    }

    pub const fn showcase_card(self) -> (u8, u8, CardBackdrop) {
        match self {
            Self::Career => (65, 0b1111_1111, CardBackdrop::Blue),
            Self::Tutorial => (0, 0b0101_0101, CardBackdrop::Blue),
            Self::Puzzles => (55, 0b1010_1010, CardBackdrop::Red),
            Self::PlayHub => (69, 0b1111_0101, CardBackdrop::Blue),
            Self::QuickMatch => (63, 0b0111_0111, CardBackdrop::Blue),
            Self::Local2P => (54, 0b1111_1111, CardBackdrop::Red),
            Self::Binder => (88, 0b0101_0101, CardBackdrop::Blue),
            Self::Gallery => (66, 0b1011_1011, CardBackdrop::Blue),
            Self::Settings => (82, 0b0111_0111, CardBackdrop::NeutralMat),
            Self::Quit => (90, 0b0001_0101, CardBackdrop::Dimmed),
        }
    }
}

/// Top-level 3 categories in Play Hub (`docs/06` §4.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HubCategory {
    #[default]
    CareerWorld,
    FreeChallenges,
    ToolsStudy,
}

impl HubCategory {
    pub const ALL: [HubCategory; 3] = [
        HubCategory::CareerWorld,
        HubCategory::FreeChallenges,
        HubCategory::ToolsStudy,
    ];

    pub const fn index(self) -> usize {
        match self {
            Self::CareerWorld => 0,
            Self::FreeChallenges => 1,
            Self::ToolsStudy => 2,
        }
    }

    pub const fn next(self) -> Self {
        match self {
            Self::CareerWorld => Self::FreeChallenges,
            Self::FreeChallenges => Self::ToolsStudy,
            Self::ToolsStudy => Self::CareerWorld,
        }
    }

    pub const fn prev(self) -> Self {
        match self {
            Self::CareerWorld => Self::ToolsStudy,
            Self::FreeChallenges => Self::CareerWorld,
            Self::ToolsStudy => Self::FreeChallenges,
        }
    }

    pub const fn label(self, locale: Locale) -> &'static str {
        match self {
            Self::CareerWorld => pick4(
                locale,
                "1. 盖亚生涯与锦标赛",
                "1. 蓋亞生涯與錦標賽",
                "1. Gaia Career & Treno",
                "1. ガイア生涯・大会",
            ),
            Self::FreeChallenges => pick4(
                locale,
                "2. 自由、双人与挑战",
                "2. 自由、雙人與挑戰",
                "2. Free, 2P & Challenges",
                "2. フリー・2P・挑戦",
            ),
            Self::ToolsStudy => pick4(
                locale,
                "3. 教学、复盘与工具",
                "3. 教學、覆盤與工具",
                "3. Study, Replays & Tools",
                "3. 講座・解析・ツール",
            ),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HubEntry {
    GaiaWorldTour,
    TrenoTournament,
    CardBinder,
    ResetCareer,
    QuickMatch,
    Local2P,
    Puzzles,
    DailyChallenge,
    Workshop,
    Tutorial,
    ReplaysCoach,
    Achievements,
    Gallery,
    Settings,
}

impl HubEntry {
    pub fn entries_for(cat: HubCategory) -> &'static [HubEntry] {
        match cat {
            HubCategory::CareerWorld => &[
                HubEntry::GaiaWorldTour,
                HubEntry::TrenoTournament,
                HubEntry::CardBinder,
                HubEntry::ResetCareer,
            ],
            HubCategory::FreeChallenges => &[
                HubEntry::QuickMatch,
                HubEntry::Local2P,
                HubEntry::Puzzles,
                HubEntry::DailyChallenge,
                HubEntry::Workshop,
            ],
            HubCategory::ToolsStudy => &[
                HubEntry::Tutorial,
                HubEntry::ReplaysCoach,
                HubEntry::Achievements,
                HubEntry::Gallery,
                HubEntry::Settings,
            ],
        }
    }

    pub const fn is_ready(self) -> bool {
        let _ = self;
        true
    }

    pub const fn status_glyph(self) -> &'static str {
        match self {
            Self::GaiaWorldTour
            | Self::TrenoTournament
            | Self::Puzzles
            | Self::DailyChallenge
            | Self::Achievements => "★",
            Self::CardBinder
            | Self::Gallery
            | Self::Settings
            | Self::Workshop
            | Self::ReplaysCoach => "●",
            Self::QuickMatch | Self::Local2P | Self::Tutorial => "▶",
            Self::ResetCareer => "·",
        }
    }

    pub const fn label(self, locale: Locale) -> &'static str {
        match self {
            Self::GaiaWorldTour => pick4(
                locale,
                "盖亚世界巡礼",
                "蓋亞世界巡禮",
                "Gaia World Tour",
                "ガイア世界巡礼",
            ),
            Self::TrenoTournament => pick4(
                locale,
                "特雷诺三轮锦标赛",
                "特雷諾三輪錦標賽",
                "Treno Tournament",
                "トレノ三回戦大会",
            ),
            Self::CardBinder => pick4(
                locale,
                "百卡收藏册 & 收藏家馆",
                "百卡收藏冊 & 收藏家館",
                "100-Card Binder & Hall",
                "百カード図鑑 & 館",
            ),
            Self::ResetCareer => pick4(
                locale,
                "新建 / 重置盖亚生涯",
                "新建 / 重設蓋亞生涯",
                "New / Reset Career",
                "キャリアを初期化",
            ),
            Self::QuickMatch => pick4(
                locale,
                "快速人机对局",
                "快速人機對局",
                "Quick Match",
                "クイック対戦",
            ),
            Self::Local2P => pick4(
                locale,
                "本地双人热座",
                "本地雙人熱座",
                "Local 2P Hotseat",
                "ローカル 2P 対戦",
            ),
            Self::Puzzles => pick4(
                locale,
                "官方 16 关残局大厅",
                "官方 16 關殘局大廳",
                "16 Official Puzzles",
                "公式 16 問パズル",
            ),
            Self::DailyChallenge => pick4(
                locale,
                "每日确定性挑战",
                "每日確定性挑戰",
                "Daily Challenge",
                "デイリーチャレンジ",
            ),
            Self::Workshop => pick4(
                locale,
                "残局工坊 & 分享码",
                "殘局工坊 & 分享碼",
                "Puzzle Workshop",
                "パズル工房",
            ),
            Self::Tutorial => pick4(
                locale,
                "5 课 16 练互动教学",
                "5 課 16 練互動教學",
                "5-Lesson Tutorial",
                "全 5 課ルール講座",
            ),
            Self::ReplaysCoach => pick4(
                locale,
                "录像馆 & Coach 复盘",
                "錄像館 & Coach 覆盤",
                "Replays & Coach",
                "リプレイ & Coach",
            ),
            Self::Achievements => pick4(
                locale,
                "成就荣誉墙",
                "成就榮譽牆",
                "Achievements Hall",
                "実績ギャラリー",
            ),
            Self::Gallery => pick4(
                locale,
                "像素美术画廊",
                "像素美術畫廊",
                "Pixel Art Gallery",
                "ピクセル画廊",
            ),
            Self::Settings => pick4(
                locale,
                "系统偏好设置",
                "系統偏好設定",
                "System Settings",
                "システム設定",
            ),
        }
    }

    pub const fn subtitle(self, locale: Locale) -> &'static str {
        match self {
            Self::GaiaWorldTour => pick4(
                locale,
                "14 地区真地图 · 75 原版 NPC · 记忆五幽灵",
                "14 地區真地圖 · 75 原版 NPC · 記憶五幽靈",
                "14 Regions HD Map · 75 PS1 NPCs · Memoria",
                "14地域地図・75名NPC・記憶の五幽霊",
            ),
            Self::TrenoTournament => pick4(
                locale,
                "特雷诺斗技场三连战 · 含第 2 轮分支",
                "特雷諾鬥技場三連戰 · 含第 2 輪分支",
                "Card Stadium 3-round bracket + R2 branch",
                "カードスタジアム三連戦・2回戦分岐",
            ),
            Self::CardBinder => pick4(
                locale,
                "10×10 物种网格 · 同种多副本箭头 · 32 阶收藏",
                "10×10 物種網格 · 同種多副本箭頭 · 32 階收藏",
                "10×10 Grid · Multi-copy arrows · 32 Ranks",
                "10×10図鑑・複数コピー矢印・32段階",
            ),
            Self::ResetCareer => pick4(
                locale,
                "清空存档并从亚历山德里亚 5 卡重新启程",
                "清空存檔並從亞歷山德里亞 5 卡重新啟程",
                "Reset career.v1.json and start fresh",
                "セーブ初期化して最初から開始",
            ),
            Self::QuickMatch => pick4(
                locale,
                "4 档 Star2 AI 或外部 TMI v1 引擎自由对战",
                "4 檔 Star2 AI 或外部 TMI v1 引擎自由對戰",
                "4 Star2 AI tiers or external TMI v1 engine",
                "4段階AI または外部TMIエンジン対戦",
            ),
            Self::Local2P => pick4(
                locale,
                "同屏防偷看切换幕布 · 双方对称多目标选择",
                "同屏防偷看切換幕布 · 雙方對稱多目標選擇",
                "Privacy curtain + symmetric target select",
                "交代スクリーン付・対称ターゲット選択",
            ),
            Self::Puzzles => pick4(
                locale,
                "16 道官方确定性残局 · 分级挑战与步数精算",
                "16 道官方確定性殘局 · 分級挑戰與步數精算",
                "16 authored puzzles · Easy/Med/Hard endgame drills",
                "公式16問パズル・詰み筋と勝率精算チャレンジ",
            ),
            Self::DailyChallenge => pick4(
                locale,
                "日期确定性发牌挑战 · 本地历史最佳与连胜",
                "日期確定性發牌挑戰 · 本地歷史最佳與連勝",
                "Date-seeded daily matchup · Best score & streaks",
                "日付シード固定対戦・ベストスコア＆連勝記録",
            ),
            Self::Workshop => pick4(
                locale,
                "三栏自定义残局编辑器 · 后台精确验题与分享码",
                "三欄自訂殘局編輯器 · 後台精確驗題與分享碼",
                "3-pane puzzle editor · Async verifier & OSC 52 codes",
                "3ペイン工房・非同期検証＆OSC 52共有コード",
            ),
            Self::Tutorial => pick4(
                locale,
                "5 课 16 练金色引导实操 · 四语温和纠错与毕业徽章",
                "5 課 16 練金色引導實操 · 四語溫和糾錯與畢業徽章",
                "5 guided lessons / 16 drills with live gold coaching",
                "全5課16演習・金色ガイド＆即時コーチング",
            ),
            Self::ReplaysCoach => pick4(
                locale,
                "真实录像归档与棋盘联动 Multi-PV Coach 全盘复盘",
                "真實錄像歸檔與棋盤聯動 Multi-PV Coach 全盤覆盤",
                "Replay archive & board-synced Multi-PV Coach scan",
                "対局リプレイ保存＆盤面連動 Multi-PV コーチ解析",
            ),
            Self::Achievements => pick4(
                locale,
                "全 9 项官方荣誉勋章 · 战绩/连锁/进化/收藏实时联动",
                "全 9 項官方榮譽勳章 · 戰績/連鎖/進化/收藏即時聯動",
                "All 9 official medals synced with matches & career",
                "全9種の公式実績メダル・戦績＆収集と連動",
            ),
            Self::Gallery => pick4(
                locale,
                "100 卡渐变与箭头 · UI 精灵 · 盖亚世界地图",
                "100 卡漸層與箭頭 · UI 精靈 · 蓋亞世界地圖",
                "100 cards + UI sprites + 160×90 Gaia map",
                "全100種カード・UI・160×90世界地図",
            ),
            Self::Settings => pick4(
                locale,
                "4 语切换 · 7 套盖亚主题 · 演出速度与手柄",
                "4 語切換 · 7 套蓋亞主題 · 演出速度與手把",
                "4 locales · 7 Gaia themes · Speed & Pad",
                "4言語・7テーマ・速度・パッド設定",
            ),
        }
    }

    pub fn right_badge(
        self,
        career: &CareerProfile,
        progress: &ProgressRecord,
        replay_count: usize,
        data: &Data,
        sprite_count: usize,
    ) -> String {
        match self {
            Self::GaiaWorldTour => format!("{}/75 NPC", career.defeated_npcs.len()),
            Self::TrenoTournament => format!("×{}", career.tournament_titles),
            Self::CardBinder => format!("{}/100", career.unique_species_count()),
            Self::ResetCareer => "Reset".into(),
            Self::QuickMatch => "4 AI".into(),
            Self::Local2P => "2P".into(),
            Self::Puzzles => format!(
                "{}/{}",
                progress.solved_puzzles.len(),
                data.puzzles.puzzles.len()
            ),
            Self::Tutorial => format!(
                "{}/{}",
                crate::app::tutorial::completed_lesson_count(progress),
                data.tutorials.lessons.len()
            ),
            Self::DailyChallenge => format!(
                "{}W",
                progress.daily_records.values().filter(|e| e.won).count()
            ),
            Self::Workshop => format!("{} Drafts", progress.workshop_drafts.len()),
            Self::ReplaysCoach => format!("{replay_count} Rec"),
            Self::Achievements => format!(
                "{}/{}",
                progress.achievements.unlocked().len(),
                tmt_core::ACHIEVEMENT_COUNT
            ),
            Self::Gallery => format!("{sprite_count} px"),
            Self::Settings => "7 Themes".into(),
        }
    }

    pub fn bullets(self, locale: Locale) -> [&'static str; 3] {
        match self {
            Self::GaiaWorldTour => [
                pick4(
                    locale,
                    "▸ 160×90 真盖亚大地图 + 14 地区防重叠实时地名标注",
                    "▸ 160×90 真蓋亞大地圖 + 14 地區防重疊即時地名標註",
                    "▸ 160×90 Gaia map with collision-free 14-region tags",
                    "▸ 160×90 ガイア地図＋全14地域ラベル表示",
                ),
                pick4(
                    locale,
                    "▸ 75 位原版 NPC（含记忆之场所五幽灵）与 4 态个性台词",
                    "▸ 75 位原版 NPC（含記憶之場所五幽靈）與 4 態個性台詞",
                    "▸ 75 canonical PS1 NPCs & 4-state banter dialogues",
                    "▸ 原作75名NPC＆記憶の五幽霊・4状態セリフ",
                ),
                pick4(
                    locale,
                    "▸ 双栏带箭头组牌、战后随机成长与 100 卡溢出双栏弃卡",
                    "▸ 雙欄帶箭頭組牌、戰後隨機成長與 100 卡溢出雙欄棄卡",
                    "▸ Dual-pane deck select, post-match growth & cap discard",
                    "▸ 矢印確認デッキ編成・試合後成長・100枚超過破棄",
                ),
            ],
            Self::TrenoTournament => [
                pick4(
                    locale,
                    "▸ 第 1 轮（觉醒者）→ 第 2 轮（分支对手）→ 决赛（艾琳）",
                    "▸ 第 1 輪（覺醒者）→ 第 2 輪（分支對手）→ 決賽（艾琳）",
                    "▸ Round 1 (Wake) → Round 2 (Branch) → Final (Erin)",
                    "▸ 1回戦 → 2回戦(分岐) → 決勝(エリン)",
                ),
                pick4(
                    locale,
                    "▸ 第 1/2 轮需全胜晋级（战败重置当前连胜进度）",
                    "▸ 第 1/2 輪需全勝晉級（戰敗重設目前連勝進度）",
                    "▸ R1 & R2 require victory (loss resets active streak)",
                    "▸ 1・2回戦は勝利必須（敗北で連勝リセット）",
                ),
                pick4(
                    locale,
                    "▸ 三连胜夺冠永久铭刻特雷诺冠军奖杯荣誉记录",
                    "▸ 三連勝奪冠永久銘刻特雷諾冠軍獎盃榮譽記錄",
                    "▸ Win all 3 rounds to claim the Treno Trophy title",
                    "▸ 3連勝でトレノ優勝トロフィーを記録",
                ),
            ],
            Self::CardBinder => [
                pick4(
                    locale,
                    "▸ 10×10 全百卡物种网格，支持未收集/已持有即时筛选",
                    "▸ 10×10 全百卡物種網格，支援未收集/已持有即時篩選",
                    "▸ 10×10 species grid with Owned/Uncollected filter",
                    "▸ 10×10全100種グリッド＆所持フィルタ",
                ),
                pick4(
                    locale,
                    "▸ [Q/E] 逐张翻阅同物种不同副本的 8 向箭头与 PTDM",
                    "▸ [Q/E] 逐張翻閱同物種不同副本的 8 向箭頭與 PTDM",
                    "▸ [Q/E] inspect every owned copy's arrows & PTDM",
                    "▸ [Q/E]で同種コピー毎の矢印・PTDMを確認",
                ),
                pick4(
                    locale,
                    "▸ [Tab] 一键进入 32 阶收藏家馆（0..1700 积分分项拆解）",
                    "▸ [Tab] 一鍵進入 32 階收藏家館（0..1700 積分分項拆解）",
                    "▸ [Tab] 32-Rank Collector Hall (0..1700 breakdown)",
                    "▸ [Tab] 32段階コレクター館 (0..1700点内訳)",
                ),
            ],
            Self::QuickMatch => [
                pick4(
                    locale,
                    "▸ 4 档 Star2+Alpha-Beta 内置 AI 或外部 --engine-p2 引擎",
                    "▸ 4 檔 Star2+Alpha-Beta 內建 AI 或外部 --engine-p2 引擎",
                    "▸ 4 Star2+Alpha-Beta AI tiers or external TMI v1",
                    "▸ 4段階AI または外部 --engine-p2 TMIエンジン",
                ),
                pick4(
                    locale,
                    "▸ 自由选择初级 / 进阶 / 全盖亚百卡池与随机/固定种子",
                    "▸ 自由選擇初級 / 進階 / 全蓋亞百卡池與隨機/固定種子",
                    "▸ Choose Starter / Standard / All-100 pool & seed",
                    "▸ 初級・中級・全100種プール＆シード指定",
                ),
                pick4(
                    locale,
                    "▸ 任意行按 [Enter] 或 [F5] 零摩擦一键开赛",
                    "▸ 任意行按 [Enter] 或 [F5] 零摩擦一鍵開賽",
                    "▸ Press [Enter] or [F5] from any row to launch",
                    "▸ [Enter] / [F5] ですぐに対戦開始",
                ),
            ],
            Self::Local2P => [
                pick4(
                    locale,
                    "▸ 本地热座防偷看切换幕布，彻底守护双方 5 张暗牌",
                    "▸ 本地熱座防偷看切換幕布，徹底守護雙方 5 張暗牌",
                    "▸ Anti-peek pass-and-play curtain hides each hand",
                    "▸ 交代スクリーンで相手の手札を完全保護",
                ),
                pick4(
                    locale,
                    "▸ 开启对称多目标选择（红蓝双方均可手动挑选攻击顺序）",
                    "▸ 開啟對稱多目標選擇（紅藍雙方均可手動挑選攻擊順序）",
                    "▸ Symmetric target selection for both Blue & Red",
                    "▸ 青・赤どちらも複数ターゲット選択が可能",
                ),
                pick4(
                    locale,
                    "▸ 胜方完整支持战后夺卡挑选与 10-0 完胜判定",
                    "▸ 勝方完整支援戰後奪卡挑選與 10-0 完勝判定",
                    "▸ Full post-match Prize Pick & 10-0 Perfect Sweep",
                    "▸ 勝利時のカード奪取選択＆10-0完全勝利対応",
                ),
            ],
            _ => [
                pick4(
                    locale,
                    "▸ 严格还原 2000 PS1 原版四方大师规则与确定性校验",
                    "▸ 嚴格還原 2000 PS1 原版四方大師規則與確定性校驗",
                    "▸ Faithful 2000 PS1 Tetra Master deterministic rules",
                    "▸ 2000年PS1原作ルールを忠実に再現",
                ),
                pick4(
                    locale,
                    "▸ 纯 24-bit TrueColor Halfblock 零白条直绘 + 7 套主题",
                    "▸ 純 24-bit TrueColor Halfblock 零白條直繪 + 7 套主題",
                    "▸ Crisp 24-bit Halfblock direct rendering + 7 themes",
                    "▸ 24-bit Halfblock直描画＋7種類のガイアテーマ",
                ),
                pick4(
                    locale,
                    "▸ 完整支持键鼠 / Xbox / PS / Switch / HID 手柄热插拔",
                    "▸ 完整支援鍵鼠 / Xbox / PS / Switch / HID 手把熱插拔",
                    "▸ Full Keyboard/Mouse + Xbox/PS/Switch/HID gamepad",
                    "▸ キーボード・マウス・各種ゲームパッド完全対応",
                ),
            ],
        }
    }

    pub fn progress_ratio(
        self,
        career: &CareerProfile,
        progress: &ProgressRecord,
        replay_count: usize,
        sprite_count: usize,
    ) -> (usize, usize) {
        match self {
            Self::GaiaWorldTour => (career.defeated_npcs.len(), 75),
            Self::TrenoTournament => (usize::from(career.tournament_round_wins), 3),
            Self::CardBinder => (career.unique_species_count(), 100),
            Self::Puzzles => (progress.solved_puzzles.len(), 16),
            Self::Tutorial => (crate::app::tutorial::completed_lesson_count(progress), 5),
            Self::Achievements => (
                progress.achievements.unlocked().len(),
                tmt_core::ACHIEVEMENT_COUNT,
            ),
            Self::DailyChallenge => (
                progress.daily_records.values().filter(|e| e.won).count(),
                progress.daily_records.len().max(1),
            ),
            Self::ReplaysCoach => (replay_count.min(20), 20),
            Self::Gallery => (sprite_count.min(112), 112),
            _ => (career.unique_species_count(), 100),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpponentKind {
    AiNovice,
    AiAdept,
    AiVeteran,
    AiMaster,
    Local2P,
    ExternalTmi,
}

impl OpponentKind {
    pub const ALL: [OpponentKind; 6] = [
        OpponentKind::AiNovice,
        OpponentKind::AiAdept,
        OpponentKind::AiVeteran,
        OpponentKind::AiMaster,
        OpponentKind::Local2P,
        OpponentKind::ExternalTmi,
    ];

    pub const fn next(self, has_external: bool) -> Self {
        let mut idx = self.index();
        loop {
            idx = (idx + 1) % Self::ALL.len();
            let cand = Self::ALL[idx];
            if !matches!(cand, Self::ExternalTmi) || has_external {
                return cand;
            }
        }
    }

    pub const fn prev(self, has_external: bool) -> Self {
        let mut idx = self.index();
        loop {
            idx = (idx + Self::ALL.len() - 1) % Self::ALL.len();
            let cand = Self::ALL[idx];
            if !matches!(cand, Self::ExternalTmi) || has_external {
                return cand;
            }
        }
    }

    const fn index(self) -> usize {
        match self {
            Self::AiNovice => 0,
            Self::AiAdept => 1,
            Self::AiVeteran => 2,
            Self::AiMaster => 3,
            Self::Local2P => 4,
            Self::ExternalTmi => 5,
        }
    }

    pub const fn ai_difficulty(self) -> Option<AiDifficulty> {
        match self {
            Self::AiNovice => Some(AiDifficulty::Novice),
            Self::AiAdept => Some(AiDifficulty::Adept),
            Self::AiVeteran => Some(AiDifficulty::Veteran),
            Self::AiMaster => Some(AiDifficulty::Master),
            Self::Local2P | Self::ExternalTmi => None,
        }
    }

    pub const fn label(self, locale: Locale) -> &'static str {
        match self {
            Self::AiNovice => pick4(
                locale,
                "AI · 新手 Novice",
                "AI · 新手 Novice",
                "AI · Novice",
                "AI · 初級 Novice",
            ),
            Self::AiAdept => pick4(
                locale,
                "AI · 熟练 Adept",
                "AI · 熟練 Adept",
                "AI · Adept",
                "AI · 中級 Adept",
            ),
            Self::AiVeteran => pick4(
                locale,
                "AI · 老手 Veteran",
                "AI · 老手 Veteran",
                "AI · Veteran",
                "AI · 上級 Veteran",
            ),
            Self::AiMaster => pick4(
                locale,
                "AI · 大师 Master",
                "AI · 大師 Master",
                "AI · Master",
                "AI · 達人 Master",
            ),
            Self::Local2P => pick4(
                locale,
                "本地双人 Local 2P",
                "本地雙人 Local 2P",
                "Local 2P Hotseat",
                "ローカル 2P 対戦",
            ),
            Self::ExternalTmi => pick4(
                locale,
                "外部 TMI v1 引擎",
                "外部 TMI v1 引擎",
                "External TMI v1 Engine",
                "外部 TMI v1 エンジン",
            ),
        }
    }

    pub const fn briefing(self, locale: Locale) -> &'static str {
        match self {
            Self::AiNovice => pick4(
                locale,
                "浅层搜索 (Depth 2 · 100ms)，适合初学箭头规则与连锁手感。",
                "淺層搜尋 (Depth 2 · 100ms)，適合初學箭頭規則與連鎖手感。",
                "Shallow search (Depth 2 · 100ms), ideal for learning arrow captures & combos.",
                "浅い探索 (Depth 2)。基本ルール習得に最適。",
            ),
            Self::AiAdept => pick4(
                locale,
                "均衡战术 (Depth 3 · 200ms)，兼顾单向直夺与对撞期望值。",
                "均衡戰術 (Depth 3 · 200ms)，兼顧單向直奪與對撞期望值。",
                "Balanced tactics (Depth 3 · 200ms) weighing arrow captures and battle odds.",
                "バランス型 (Depth 3)。無防備奪取とバトル勝率を両立。",
            ),
            Self::AiVeteran => pick4(
                locale,
                "深度博弈 (Depth 4 · 350ms)，积极寻找高收益 1-hop Combo 链。",
                "深度博弈 (Depth 4 · 350ms)，積極尋找高收益 1-hop Combo 鏈。",
                "Deep search (Depth 4 · 350ms) actively hunting high-value 1-hop Combos.",
                "深い探索 (Depth 4)。高効率なコンボ連鎖を狙う。",
            ),
            Self::AiMaster => pick4(
                locale,
                "大师引擎 (Depth 6 · 550ms)，Star2+Alpha-Beta 全力推演残局！",
                "大師引擎 (Depth 6 · 550ms)，Star2+Alpha-Beta 全力推演殘局！",
                "Master search (Depth 6 · 550ms) with Star2 + Alpha-Beta endgame precision.",
                "達人エンジン (Depth 6)。Star2+Alpha-Betaで終盤まで読み切る。",
            ),
            Self::Local2P => pick4(
                locale,
                "本地双人热座：开启防偷看幕布与双方对称多目标选择。",
                "本地雙人熱座：開啟防偷看幕布與雙方對稱多目標選擇。",
                "Local 2P Hotseat: anti-peek curtain + symmetric target selection enabled.",
                "ローカル2P対戦：交代スクリーン＆対称ターゲット選択有効。",
            ),
            Self::ExternalTmi => pick4(
                locale,
                "外部 TMI v1 引擎：严格经 BotView 隔离信息并开启对称多目标选择。",
                "外部 TMI v1 引擎：嚴格經 BotView 隔離資訊並開啟對稱多目標選擇。",
                "External TMI v1 process: strict BotView isolation + symmetric target selection.",
                "外部TMI v1エンジン：BotView隔離＆対称ターゲット選択有効。",
            ),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuickPoolTier {
    Starter,
    Standard,
    AllGaia,
}

impl QuickPoolTier {
    pub const fn next(self) -> Self {
        match self {
            Self::Starter => Self::Standard,
            Self::Standard => Self::AllGaia,
            Self::AllGaia => Self::Starter,
        }
    }

    pub const fn prev(self) -> Self {
        match self {
            Self::Starter => Self::AllGaia,
            Self::Standard => Self::Starter,
            Self::AllGaia => Self::Standard,
        }
    }

    pub const fn max_species_id(self) -> u8 {
        match self {
            Self::Starter => 29,
            Self::Standard => 64,
            Self::AllGaia => 99,
        }
    }

    pub const fn label(self, locale: Locale) -> &'static str {
        match self {
            Self::Starter => pick4(
                locale,
                "初级卡池 (#001-#030)",
                "初級卡池 (#001-#030)",
                "Starter Pool (#001-#030)",
                "初級プール (#001-#030)",
            ),
            Self::Standard => pick4(
                locale,
                "进阶卡池 (#001-#065)",
                "進階卡池 (#001-#065)",
                "Standard Pool (#001-#065)",
                "中級プール (#001-#065)",
            ),
            Self::AllGaia => pick4(
                locale,
                "全盖亚百卡 (#001-#100)",
                "全蓋亞百卡 (#001-#100)",
                "All 100 Gaia Cards",
                "全100種ガイアカード",
            ),
        }
    }
}

#[derive(Debug, Clone)]
pub struct QuickSetupState {
    pub cursor: usize,
    pub opponent: OpponentKind,
    pub pool_tier: QuickPoolTier,
    pub seed_override: Option<u32>,
}

impl QuickSetupState {
    pub fn new(has_external: bool) -> Self {
        Self {
            cursor: 0,
            opponent: if has_external {
                OpponentKind::ExternalTmi
            } else {
                OpponentKind::AiAdept
            },
            pool_tier: QuickPoolTier::Standard,
            seed_override: None,
        }
    }
}

pub struct TitleRenderOut {
    pub menu_items: Vec<HitRect>,
    pub footer_buttons: Vec<HitRect>,
    pub lang_pill: Option<HitRect>,
    pub theme_pill: Option<HitRect>,
}

fn logo_gradient_colors(theme_id: ThemeId, th: &ThemePalette) -> [Color; 4] {
    match theme_id {
        ThemeId::FF9Classic => [
            Color::Rgb(0xFF, 0xEA, 0x9C), // Radiant royal gold
            Color::Rgb(0xEC, 0xC8, 0x6E), // Antique FF9 gold
            Color::Rgb(0xEA, 0xE2, 0xD0), // Warm parchment ivory
            Color::Rgb(0xAE, 0xC4, 0xE2), // Classic FF9 slate silver
        ],
        ThemeId::Alexandria => [
            Color::Rgb(0xFF, 0xEB, 0xA8),
            Color::Rgb(0xE8, 0xC2, 0x72),
            Color::Rgb(0xD4, 0x9E, 0x58),
            Color::Rgb(0xB8, 0x7C, 0x42),
        ],
        ThemeId::Treno => [
            Color::Rgb(0xFF, 0xEE, 0x96),
            Color::Rgb(0xF2, 0xC8, 0x5B),
            Color::Rgb(0xC8, 0x9E, 0xEE),
            Color::Rgb(0x98, 0x72, 0xD4),
        ],
        ThemeId::Lindblum => [
            Color::Rgb(0xFF, 0xE6, 0x9E),
            Color::Rgb(0xD8, 0xB0, 0x6C),
            Color::Rgb(0x9C, 0xCC, 0xE2),
            Color::Rgb(0x6E, 0xA6, 0xC4),
        ],
        ThemeId::Memoria => [
            Color::Rgb(0xE6, 0xF6, 0xFF),
            Color::Rgb(0x9C, 0xD2, 0xFF),
            Color::Rgb(0x8A, 0xA4, 0xF0),
            Color::Rgb(0xD8, 0x86, 0xC2),
        ],
        ThemeId::AmberCrt => [
            Color::Rgb(0xFF, 0xF0, 0xA8),
            Color::Rgb(0xFF, 0xC8, 0x4A),
            Color::Rgb(0xE8, 0x9E, 0x32),
            Color::Rgb(0xBE, 0x72, 0x1E),
        ],
        ThemeId::Mono => [th.border_focus, th.text, th.text_dim, th.border],
    }
}

/// Restrained 30fps golden/slate drifting stardust particles on Title backdrop (frozen in Instant).
fn draw_ambient_dust(
    buf: &mut Buffer,
    area: Rect,
    theme_id: ThemeId,
    anim_speed: AnimSpeed,
    clock_ms: u64,
    th: &ThemePalette,
) {
    if area.width < 24 || area.height < 10 || theme_id == ThemeId::Mono {
        return;
    }
    let phase = if anim_speed == AnimSpeed::Instant {
        0u64
    } else {
        clock_ms / 190
    };
    let (c_dim, c_mid, c_gold) = (
        Color::Rgb(0x36, 0x45, 0x60),
        Color::Rgb(0x4C, 0x5E, 0x7E),
        Color::Rgb(0xA8, 0x90, 0x52),
    );
    for dy in 1..area.height.saturating_sub(1) {
        let y = area.y + dy;
        for dx in 2..area.width.saturating_sub(2) {
            let x = area.x + dx;
            let hash = u64::from(dx)
                .wrapping_mul(37)
                .wrapping_add(u64::from(dy).wrapping_mul(91))
                .wrapping_add(u64::from(dx ^ dy).wrapping_mul(17));
            if !hash.is_multiple_of(89) {
                continue;
            }
            let wave = (phase.wrapping_add(hash / 89)) % 12;
            let (sym, fg) = match wave {
                0 | 1 | 11 => continue,
                2 | 10 => ("·", c_dim),
                3 | 9 => ("·", c_mid),
                4 | 8 => ("∙", c_mid),
                5 | 7 => ("·", c_gold),
                _ => ("∙", c_gold),
            };
            buf[(x, y)]
                .set_symbol(sym)
                .set_style(Style::default().fg(fg).bg(th.panel_bg));
        }
    }
}

/// Render the QBT-grade Royal Double-Bordered Centered Title Stage.
#[allow(clippy::too_many_arguments)]
pub fn render_title_stage(
    frame: &mut Frame,
    area: Rect,
    cursor: usize,
    career: &CareerProfile,
    progress: &ProgressRecord,
    has_career_save: bool,
    data: &Data,
    sprites: &Sprites,
    locale: Locale,
    theme_id: ThemeId,
    theme: &ThemePalette,
    glyphs: &PromptGlyphs,
    graphics_mode: GraphicsMode,
    anim_speed: AnimSpeed,
    clock_ms: u64,
    engine_p2: Option<&str>,
) -> TitleRenderOut {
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
    let viewport_h = area.height.saturating_sub(footer_h);
    let viewport = Rect::new(area.x, area.y, area.width, viewport_h);
    let footer = Rect::new(area.x, area.y + viewport_h, area.width, footer_h);

    // Center the unified antique-gold double-bordered royal stage (`min(124, W) × min(42, H)`)
    let stage_w = viewport.width.min(124);
    let stage_h = viewport.height.min(42);
    let stage_x = viewport.x + viewport.width.saturating_sub(stage_w) / 2;
    let stage_y = viewport.y + viewport.height.saturating_sub(stage_h) / 2;
    let stage = Rect::new(stage_x, stage_y, stage_w, stage_h);

    let mut menu_items = Vec::new();
    let mut lang_pill = None;
    let mut theme_pill = None;

    {
        let buf = frame.buffer_mut();
        let inner = render_royal_panel(
            buf,
            stage,
            Some("TETRA MASTER TUI · FFIX"),
            theme.panel_bg,
            theme.border_focus,
            theme,
        );

        // Engraved clickable right pills on top double rail: `[G] 简中` & `[T] Theme`
        if stage.width >= 58 {
            let lang_txt = format!(" [G] {} ", locale.short_label());
            let theme_txt = format!(" [T] {} ", theme_id.label(locale));
            let lw = lang_txt.width() as u16;
            let tw = theme_txt.width() as u16;
            let lx = (stage.x + stage.width).saturating_sub(lw + 3);
            let lr = Rect::new(lx, stage.y, lw, 1);
            lang_pill = Some(lr);
            buf.set_string(
                lx,
                stage.y,
                &lang_txt,
                Style::default()
                    .fg(theme.select_fg)
                    .bg(theme.select_bg)
                    .add_modifier(Modifier::BOLD),
            );
            if lx > stage.x + 30 + tw {
                let tx = lx.saturating_sub(tw + 1);
                let tr = Rect::new(tx, stage.y, tw, 1);
                theme_pill = Some(tr);
                buf.set_string(
                    tx,
                    stage.y,
                    &theme_txt,
                    Style::default()
                        .fg(theme.accent)
                        .bg(theme.panel_bg_alt)
                        .add_modifier(Modifier::BOLD),
                );
            }
        }

        // Restrained drifting stardust across the royal stage
        draw_ambient_dust(buf, inner, theme_id, anim_speed, clock_ms, theme);

        // 1. Hero Banner: 4-row solid halfblock gradient `TETRA MASTER` logo (+ `ui/title_crest.px` on wide!)
        let use_4row = inner.height >= 20;
        let hero_h: u16 = if use_4row { 7 } else { 5 };
        let hero_rect = Rect::new(inner.x, inner.y, inner.width, hero_h.min(inner.height));
        let grad = logo_gradient_colors(theme_id, theme);

        // Optional pixel crest flanking the logo on wide viewports (`>= 94` inner width)
        if use_4row
            && inner.width >= 94
            && graphics_mode == GraphicsMode::Halfblock
            && let Some(crest) = sprites.get("ui/title_crest.px")
        {
            let crest_w = 10u16;
            let crest_h = 5u16.min(hero_rect.height);
            let left_cx = hero_rect.x + 2;
            let right_cx = (hero_rect.x + hero_rect.width).saturating_sub(crest_w + 2);
            render_sprite_halfblock(
                buf,
                Rect::new(left_cx, hero_rect.y + 1, crest_w, crest_h),
                crest,
                CardBackdrop::Solid(theme.panel_bg),
                theme,
            );
            render_sprite_halfblock(
                buf,
                Rect::new(right_cx, hero_rect.y + 1, crest_w, crest_h),
                crest,
                CardBackdrop::Solid(theme.panel_bg),
                theme,
            );
        }

        let logo_top = hero_rect.y + u16::from(use_4row);
        if use_4row {
            for (row_idx, line) in LOGO_4ROW.iter().enumerate() {
                draw_centered_text(
                    buf,
                    hero_rect,
                    logo_top + row_idx as u16,
                    line,
                    Style::default()
                        .fg(grad[row_idx])
                        .bg(theme.panel_bg)
                        .add_modifier(Modifier::BOLD),
                );
            }
        } else {
            for (row_idx, line) in LOGO_3ROW.iter().enumerate() {
                draw_centered_text(
                    buf,
                    hero_rect,
                    logo_top + row_idx as u16,
                    line,
                    Style::default()
                        .fg(grad[row_idx])
                        .bg(theme.panel_bg)
                        .add_modifier(Modifier::BOLD),
                );
            }
        }

        let sub_y = logo_top + if use_4row { 4 } else { 3 };
        if sub_y < hero_rect.y + hero_rect.height {
            draw_centered_text(
                buf,
                hero_rect,
                sub_y,
                pick4(
                    locale,
                    "─────  四 方 大 师 · Final Fantasy IX Edition  ─────",
                    "─────  四 方 大 師 · Final Fantasy IX Edition  ─────",
                    "─────  Final Fantasy IX · Authentic PS1 Edition  ─────",
                    "─────  クアッドミスト · Final Fantasy IX Edition  ─────",
                ),
                Style::default().fg(theme.accent).bg(theme.panel_bg),
            );
        }

        // Subtle horizontal divider separating Hero Banner from Golden-Ratio Split Stage
        let div_y = inner.y + hero_h;
        if div_y + 4 < inner.y + inner.height {
            for x in (inner.x + 2)..(inner.x + inner.width.saturating_sub(2)) {
                buf[(x, div_y)]
                    .set_symbol("─")
                    .set_style(Style::default().fg(theme.border_subtle).bg(theme.panel_bg));
            }
            let mid_rect = Rect::new(
                inner.x,
                div_y + 1,
                inner.width,
                (inner.y + inner.height).saturating_sub(div_y + 1),
            );

            let show_showcase = mid_rect.width >= 76 && mid_rect.height >= 12;
            let left_w = if show_showcase {
                (mid_rect.width * 52 / 100).clamp(38, 62)
            } else {
                mid_rect.width
            };
            let left_col = Rect::new(mid_rect.x, mid_rect.y, left_w, mid_rect.height);

            // 2. Left Menu Column (clean spacious entries, zero nested floating box!)
            let row_step: u16 = if left_col.height >= (TitleMenuItem::ALL.len() as u16) * 2 {
                2
            } else {
                1
            };
            let menu_total_h = (TitleMenuItem::ALL.len() as u16) * row_step;
            let start_y = left_col.y + left_col.height.saturating_sub(menu_total_h) / 2;

            for (idx, item) in TitleMenuItem::ALL.iter().enumerate() {
                let y = start_y + (idx as u16) * row_step;
                if y >= left_col.y + left_col.height {
                    break;
                }
                let r = Rect::new(left_col.x + 2, y, left_col.width.saturating_sub(4), 1);
                menu_items.push(r);
                let selected = idx == cursor;
                let bg = if selected {
                    theme.select_bg
                } else {
                    theme.panel_bg
                };
                let fg = if selected {
                    theme.select_fg
                } else {
                    theme.text
                };
                let st = Style::default().fg(fg).bg(bg).add_modifier(if selected {
                    Modifier::BOLD
                } else {
                    Modifier::empty()
                });
                for x in r.x..(r.x + r.width) {
                    buf[(x, y)].set_symbol(" ").set_style(st);
                }
                let ptr = if selected { "☞" } else { " " };
                let glyph = item.status_glyph();
                let lbl = item.label(locale, career, has_career_save);
                let badge = item.right_badge(career, progress, sprites.len());
                let badge_style = Style::default()
                    .fg(if selected {
                        theme.arrow_gold
                    } else {
                        theme.accent
                    })
                    .bg(bg);
                draw_row_with_right_badge(
                    buf,
                    r,
                    r.x + 1,
                    &format!("{ptr} {glyph} {lbl}"),
                    st,
                    &badge,
                    badge_style,
                );
            }

            if let Some(cmd) = engine_p2
                && left_col.height > menu_total_h + 1
            {
                draw_centered_text(
                    buf,
                    left_col,
                    left_col.y + left_col.height - 1,
                    &format!("TMI Engine P2: {cmd}"),
                    Style::default().fg(theme.ok).bg(theme.panel_bg),
                );
            }

            // 3. Center Hairline + Right Focus-Reactive Mounted `32×40` Card Showcase
            if show_showcase {
                let div_x = mid_rect.x + left_w;
                for y in (mid_rect.y + 1)..(mid_rect.y + mid_rect.height.saturating_sub(1)) {
                    buf[(div_x, y)]
                        .set_symbol("│")
                        .set_style(Style::default().fg(theme.border_subtle).bg(theme.panel_bg));
                }

                let right_col = Rect::new(
                    div_x + 1,
                    mid_rect.y,
                    mid_rect.width.saturating_sub(left_w + 1),
                    mid_rect.height,
                );
                let item = TitleMenuItem::ALL[cursor.min(TitleMenuItem::ALL.len() - 1)];
                let (species_id, arrow_bits, backdrop) = item.showcase_card();
                if let Some(sp) = data.cards.get(species_id) {
                    let name = data.card_name(locale, species_id);
                    let code = sp.instantiate(Arrows(arrow_bits)).display_code();
                    let art_h = right_col.height.saturating_sub(5).clamp(8, 22);
                    let art_w = (art_h * 8 / 5)
                        .min(right_col.width.saturating_sub(4))
                        .max(16);
                    let cx = right_col.x + right_col.width.saturating_sub(art_w) / 2;
                    let cy = right_col.y + right_col.height.saturating_sub(art_h + 4) / 2;
                    let owner = match backdrop {
                        CardBackdrop::Blue => Some(Owner::Player),
                        CardBackdrop::Red => Some(Owner::Opponent),
                        _ => None,
                    };
                    render_showcase_card(
                        buf,
                        Rect::new(cx, cy, art_w, art_h),
                        species_id,
                        Arrows(arrow_bits),
                        &code,
                        backdrop,
                        owner,
                        data,
                        sprites,
                        locale,
                        theme,
                        graphics_mode,
                    );

                    let info_y =
                        (cy + art_h + 1).min(right_col.y + right_col.height.saturating_sub(3));
                    let stars = "★".repeat(usize::from((sp.rarity / 2).clamp(1, 5)));
                    draw_centered_text(
                        buf,
                        right_col,
                        info_y,
                        &format!("#{:03}  {name}  [{code}]  {stars}", species_id + 1),
                        Style::default()
                            .fg(theme.select_fg)
                            .bg(theme.panel_bg)
                            .add_modifier(Modifier::BOLD),
                    );

                    let bd = career.collector_breakdown();
                    let pill = format!(
                        " ★ Lv.{:02} {} ({}/1700) · {}/100 · {}W/{}L ",
                        bd.level.rank_number,
                        bd.level.rank,
                        bd.level.points,
                        bd.unique_species,
                        career.wins,
                        career.losses,
                    );
                    draw_centered_text(
                        buf,
                        right_col,
                        info_y + 1,
                        &pill,
                        Style::default()
                            .fg(theme.arrow_gold)
                            .bg(theme.panel_bg_alt)
                            .add_modifier(Modifier::BOLD),
                    );
                }
            }
        }
    }

    // Bottom clickable ButtonBar
    let specs = [
        ButtonSpec::new(
            pick4(
                locale,
                "[Enter] 确认",
                "[Enter] 確認",
                "[Enter] Select",
                "[Enter] 決定",
            ),
            theme.accent,
        ),
        ButtonSpec::new(
            pick4(locale, "[T] 主题", "[T] 主題", "[T] Theme", "[T] テーマ"),
            theme.border_focus,
        ),
        ButtonSpec::new(
            pick4(locale, "[G] 语言", "[G] 語言", "[G] Lang", "[G] 言語"),
            theme.blue_accent,
        ),
        ButtonSpec::new(
            pick4(locale, "[?] 帮助", "[?] 說明", "[?] Help", "[?] ヘルプ"),
            theme.ok,
        ),
        ButtonSpec::new(
            pick4(locale, "[Q] 退出", "[Q] 離開", "[Q] Quit", "[Q] 終了"),
            theme.danger,
        ),
    ];
    let footer_buttons = render_button_bar(
        frame,
        footer,
        &specs,
        0,
        false,
        ButtonOrientation::Horizontal,
        1,
        theme,
        glyphs,
    );

    TitleRenderOut {
        menu_items,
        footer_buttons,
        lang_pill,
        theme_pill,
    }
}

pub struct HubRenderOut {
    pub tab_rects: Vec<HitRect>,
    pub item_rects: Vec<HitRect>,
    pub footer_buttons: Vec<HitRect>,
}

/// Render the QBT/TTT-grade Play Hub:
/// - Top 3-row Royal Double-Bordered Status Header + 3-category horizontal `ButtonBar` tabs
/// - Left 42% 2-row high-density list (status glyph + title + right progress badge + subtitle)
/// - Right 58% twin mounted sub-panels (Upper: rules + progress bar; Lower: HD pixel art + Top-5 roster)
/// - Bottom 3-row clickable `ButtonBar`
#[allow(clippy::too_many_arguments)]
pub fn render_play_hub(
    frame: &mut Frame,
    area: Rect,
    category: HubCategory,
    cursor: usize,
    career: &CareerProfile,
    progress: &ProgressRecord,
    replay_count: usize,
    data: &Data,
    sprites: &Sprites,
    locale: Locale,
    theme: &ThemePalette,
    glyphs: &PromptGlyphs,
    graphics_mode: GraphicsMode,
) -> HubRenderOut {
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
    let tab_h = 3u16;
    let footer_h = 3u16;
    let body_h = area.height.saturating_sub(hdr_h + tab_h + footer_h);

    let hdr_rect = Rect::new(area.x, area.y, area.width, hdr_h);
    let tab_rect = Rect::new(area.x, area.y + hdr_h, area.width, tab_h);
    let body = Rect::new(area.x, area.y + hdr_h + tab_h, area.width, body_h);
    let footer = Rect::new(
        area.x,
        area.y + hdr_h + tab_h + body_h,
        area.width,
        footer_h,
    );

    // 1. Top 3-row Royal Double-Bordered Overview Status Header
    {
        let buf = frame.buffer_mut();
        let bd = career.collector_breakdown();
        let hi = render_royal_panel(
            buf,
            hdr_rect,
            Some(pick4(
                locale,
                "四方大师 · 模式总览大厅 (Play Hub)",
                "四方大師 · 模式總覽大廳 (Play Hub)",
                "TETRA MASTER · Play Hub",
                "クアッドミスト · プレイハブ",
            )),
            theme.panel_bg,
            theme.border_focus,
            theme,
        );
        let summary = format!(
            " ★ {} Lv.{:02} {} ({}/1700)  │  {}: {}/100  │  {}: {}/{}  │  {}W/{}L/{}D  │  {}: ×{}  │  {}P/{}T ",
            pick4(locale, "收藏家", "收藏家", "Collector", "コレクター"),
            bd.level.rank_number,
            bd.level.rank,
            bd.level.points,
            pick4(locale, "物种", "物種", "Species", "種"),
            bd.unique_species,
            pick4(locale, "库存", "庫存", "Cards", "所持"),
            career.inventory.cards().len(),
            INVENTORY_CAP,
            career.wins,
            career.losses,
            career.draws,
            pick4(
                locale,
                "特雷诺冠军",
                "特雷諾冠軍",
                "Treno Titles",
                "トレノ優勝"
            ),
            career.tournament_titles,
            data.puzzles.puzzles.len(),
            data.tutorials.lessons.len(),
        );
        draw_text_clipped(
            buf,
            hi,
            hi.x,
            hi.y,
            &summary,
            Style::default()
                .fg(theme.select_fg)
                .bg(theme.panel_bg)
                .add_modifier(Modifier::BOLD),
        );
    }

    // 2. 3-Category Horizontal ButtonBar Tabs
    let tab_specs = [
        ButtonSpec::new(HubCategory::CareerWorld.label(locale), theme.accent),
        ButtonSpec::new(HubCategory::FreeChallenges.label(locale), theme.blue_accent),
        ButtonSpec::new(HubCategory::ToolsStudy.label(locale), theme.ok),
    ];
    let tab_rects = render_button_bar(
        frame,
        tab_rect,
        &tab_specs,
        category.index(),
        true,
        ButtonOrientation::Horizontal,
        1,
        theme,
        glyphs,
    );

    // 3. Body: Left (42%) 2-Row List + Right (58%) Twin Mounted Sub-Panels
    let left_w = (body.width * 42 / 100).clamp(32, 54).min(body.width);
    let left_rect = Rect::new(body.x, body.y, left_w, body.height);
    let right_rect = Rect::new(
        body.x + left_w,
        body.y,
        body.width.saturating_sub(left_w),
        body.height,
    );

    let entries = HubEntry::entries_for(category);
    let clamped_cursor = cursor.min(entries.len().saturating_sub(1));
    let active_entry = entries[clamped_cursor];
    let mut item_rects = Vec::with_capacity(entries.len());

    {
        let buf = frame.buffer_mut();
        let li = render_ff9_panel(buf, left_rect, Some(category.label(locale)), true, theme);
        let two_row = li.height > (entries.len() as u16) * 2;
        let row_h: u16 = if two_row { 2 } else { 1 };
        let gap: u16 = if li.height >= (entries.len() as u16) * 3 {
            1
        } else {
            0
        };

        for (idx, entry) in entries.iter().enumerate() {
            let y = li.y + (idx as u16) * (row_h + gap);
            if y >= li.y + li.height {
                break;
            }
            let h = row_h.min((li.y + li.height).saturating_sub(y));
            let r = Rect::new(li.x, y, li.width, h);
            item_rects.push(r);

            let selected = idx == clamped_cursor;
            let ready = entry.is_ready();
            let bg = if selected {
                theme.select_bg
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

            let fg = if selected {
                theme.select_fg
            } else if ready {
                theme.text
            } else {
                theme.text_dim
            };
            let title_st = Style::default().fg(fg).bg(bg).add_modifier(if selected {
                Modifier::BOLD
            } else {
                Modifier::empty()
            });
            let ptr = if selected { "☞" } else { " " };
            let glyph = entry.status_glyph();
            let badge = entry.right_badge(career, progress, replay_count, data, sprites.len());
            let badge_st = Style::default()
                .fg(if selected {
                    theme.arrow_gold
                } else if ready {
                    theme.accent
                } else {
                    theme.text_dim
                })
                .bg(bg);
            draw_row_with_right_badge(
                buf,
                Rect::new(r.x, y, r.width, 1),
                r.x + 1,
                &format!("{ptr} {glyph} {}", entry.label(locale)),
                title_st,
                &badge,
                badge_st,
            );
            if h >= 2 {
                draw_text_clipped(
                    buf,
                    r,
                    r.x + 5,
                    y + 1,
                    entry.subtitle(locale),
                    Style::default()
                        .fg(if selected { theme.text } else { theme.text_dim })
                        .bg(bg),
                );
            }
        }

        // Right Column: Twin Mounted Sub-Panels (Upper: Dossier & Progress Bar; Lower: Visual Showcase & Top 5)
        if right_rect.width >= 28 && right_rect.height >= 12 {
            let upper_h = (right_rect.height * 42 / 100).clamp(7, 12);
            let upper_rect = Rect::new(right_rect.x, right_rect.y, right_rect.width, upper_h);
            let lower_rect = Rect::new(
                right_rect.x,
                right_rect.y + upper_h,
                right_rect.width,
                right_rect.height.saturating_sub(upper_h),
            );

            // Upper Sub-Panel: Mode Dossier + Bullet Highlights + Visual Progress Bar
            let ui_box = render_ff9_panel(
                buf,
                upper_rect,
                Some(active_entry.label(locale)),
                false,
                theme,
            );
            let bullets = active_entry.bullets(locale);
            for (i, line) in bullets.iter().enumerate() {
                let y = ui_box.y + i as u16;
                if y + 2 >= ui_box.y + ui_box.height {
                    break;
                }
                draw_text_clipped(
                    buf,
                    ui_box,
                    ui_box.x + 1,
                    y,
                    line,
                    Style::default().fg(theme.text).bg(theme.panel_bg),
                );
            }

            let (cur_p, max_p) =
                active_entry.progress_ratio(career, progress, replay_count, sprites.len());
            let pct = (cur_p * 100).checked_div(max_p).unwrap_or(0);
            let bar = format_progress_bar(cur_p, max_p, 16);
            let prog_y = ui_box.y + ui_box.height.saturating_sub(2);
            draw_text_clipped(
                buf,
                ui_box,
                ui_box.x + 1,
                prog_y,
                &format!(
                    "{}: {bar} {cur_p}/{max_p} ({pct}%)",
                    pick4(locale, "模式进度", "模式進度", "Progress", "進捗")
                ),
                Style::default()
                    .fg(theme.arrow_gold)
                    .bg(theme.panel_bg)
                    .add_modifier(Modifier::BOLD),
            );
            let status_note = pick4(
                locale,
                "★ 状态：已完整接线，按 [Enter] 立即进入体验",
                "★ 狀態：已完整接線，按 [Enter] 立即進入體驗",
                "★ Status: Ready — press [Enter] to play now",
                "★ ステータス：プレイ可能（[Enter]で開始）",
            );
            draw_text_clipped(
                buf,
                ui_box,
                ui_box.x + 1,
                prog_y + 1,
                status_note,
                Style::default().fg(theme.ok).bg(theme.panel_bg),
            );

            // Lower Sub-Panel: Visual Pixel Showcase (Left) + Top-5 Career Roster (Right)
            if lower_rect.height >= 6 {
                let lo_title = pick4(
                    locale,
                    "视觉展柜 · 盖亚主力阵容",
                    "視覺展櫃 · 蓋亞主力陣容",
                    "Visual Showcase & Top-5 Roster",
                    "ビジュアル展示・主力5枚",
                );
                let li_box = render_ff9_panel(buf, lower_rect, Some(lo_title), false, theme);
                let split_side = li_box.width >= 48;
                let art_w_avail = if split_side {
                    (li_box.width * 52 / 100).max(20)
                } else {
                    li_box.width
                };
                let art_box = Rect::new(li_box.x, li_box.y, art_w_avail, li_box.height);

                match active_entry {
                    HubEntry::GaiaWorldTour => {
                        if let Some(map) = sprites.world_map() {
                            render_sprite_halfblock(
                                buf,
                                art_box,
                                map,
                                CardBackdrop::Solid(Color::Rgb(0x16, 0x2C, 0x3E)),
                                theme,
                            );
                        }
                    }
                    HubEntry::TrenoTournament => {
                        if let Some(trophy) = sprites.get("ui/treno_trophy.px") {
                            let ch = art_box.height.min(16);
                            let cw = (ch * 8 / 5).min(art_box.width);
                            let cx = art_box.x + art_box.width.saturating_sub(cw) / 2;
                            render_sprite_halfblock(
                                buf,
                                Rect::new(cx, art_box.y, cw, ch),
                                trophy,
                                CardBackdrop::NeutralMat,
                                theme,
                            );
                        }
                    }
                    _ => {
                        let sid = match active_entry {
                            HubEntry::CardBinder => {
                                career.inventory.cards().last().map_or(65, |c| c.species_id)
                            }
                            HubEntry::Local2P => 54,
                            HubEntry::QuickMatch => 63,
                            HubEntry::Gallery => 69,
                            HubEntry::Settings => 82,
                            _ => 65,
                        };
                        let code = data
                            .cards
                            .get(sid)
                            .map(|s| s.instantiate(Arrows(0b1111_0101)).display_code())
                            .unwrap_or_else(|| "0P00".into());
                        let ch = art_box.height.min(16);
                        let cw = (ch * 8 / 5).min(art_box.width).max(12);
                        let cx = art_box.x + art_box.width.saturating_sub(cw) / 2;
                        let cy = art_box.y + art_box.height.saturating_sub(ch) / 2;
                        render_showcase_card(
                            buf,
                            Rect::new(cx, cy, cw, ch),
                            sid,
                            Arrows(0b1111_0101),
                            &code,
                            CardBackdrop::Blue,
                            Some(Owner::Player),
                            data,
                            sprites,
                            locale,
                            theme,
                            graphics_mode,
                        );
                    }
                }

                // Right Half of Lower Sub-Panel: Live Top-5 Career Strongest Cards!
                if split_side {
                    let rx = li_box.x + art_w_avail + 1;
                    let rw = li_box.width.saturating_sub(art_w_avail + 1);
                    let r_box = Rect::new(rx, li_box.y, rw, li_box.height);
                    for y in li_box.y..(li_box.y + li_box.height) {
                        buf[(li_box.x + art_w_avail, y)]
                            .set_symbol("│")
                            .set_style(Style::default().fg(theme.border_subtle).bg(theme.panel_bg));
                    }
                    draw_text_clipped(
                        buf,
                        r_box,
                        r_box.x + 1,
                        r_box.y,
                        pick4(
                            locale,
                            "★ 当前生涯主力 5 强",
                            "★ 目前生涯主力 5 強",
                            "★ Top-5 Career Cards",
                            "★ キャリア主力 5 枚",
                        ),
                        Style::default()
                            .fg(theme.accent)
                            .bg(theme.panel_bg)
                            .add_modifier(Modifier::BOLD),
                    );
                    let mut top_cards = career.inventory.cards().to_vec();
                    top_cards.sort_by(|a, b| {
                        let sa = u16::from(a.atk)
                            + u16::from(a.pdef)
                            + u16::from(a.mdef)
                            + u16::from(a.arrows.0.count_ones() as u8) * 10;
                        let sb = u16::from(b.atk)
                            + u16::from(b.pdef)
                            + u16::from(b.mdef)
                            + u16::from(b.arrows.0.count_ones() as u8) * 10;
                        sb.cmp(&sa)
                    });
                    for (i, c) in top_cards.iter().take(5).enumerate() {
                        let y = r_box.y + 2 + i as u16;
                        if y >= r_box.y + r_box.height {
                            break;
                        }
                        let cname = data.card_name(locale, c.species_id);
                        draw_text_clipped(
                            buf,
                            r_box,
                            r_box.x + 1,
                            y,
                            &format!(
                                "{}. {:03} {} [{}] {}↗",
                                i + 1,
                                c.species_id + 1,
                                cname,
                                c.display_code(),
                                c.arrows.0.count_ones()
                            ),
                            Style::default().fg(theme.text).bg(theme.panel_bg),
                        );
                    }
                }
            }
        }
    }

    // 4. Bottom Clickable ButtonBar
    let footer_specs = [
        ButtonSpec::new(
            pick4(
                locale,
                "[Enter] 进入模式",
                "[Enter] 進入模式",
                "[Enter] Open Mode",
                "[Enter] モード開始",
            ),
            theme.accent,
        ),
        ButtonSpec::new(
            pick4(
                locale,
                "[←/→] 切换分类",
                "[←/→] 切換分類",
                "[←/→] Switch Tab",
                "[←/→] カテゴリ",
            ),
            theme.blue_accent,
        ),
        ButtonSpec::new(
            pick4(locale, "[T] 主题", "[T] 主題", "[T] Theme", "[T] テーマ"),
            theme.border_focus,
        ),
        ButtonSpec::new(
            pick4(
                locale,
                "[Esc] 返回标题",
                "[Esc] 返回標題",
                "[Esc] Title",
                "[Esc] タイトルへ",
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

    HubRenderOut {
        tab_rects,
        item_rects,
        footer_buttons,
    }
}

pub struct SetupRenderOut {
    pub row_rects: Vec<HitRect>,
    pub footer_buttons: Vec<HitRect>,
}

/// Full two-column Quick Match Setup (instant launch on `Enter`, `F5`, or clicking Start button!).
#[allow(clippy::too_many_arguments)]
pub fn render_quick_setup(
    frame: &mut Frame,
    area: Rect,
    setup: &QuickSetupState,
    engine_p2: Option<&str>,
    data: &Data,
    sprites: &Sprites,
    locale: Locale,
    theme: &ThemePalette,
    glyphs: &PromptGlyphs,
    graphics_mode: GraphicsMode,
) -> SetupRenderOut {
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

    let left_w = (body.width * 52 / 100).clamp(36, 62).min(body.width);
    let left_rect = Rect::new(body.x, body.y, left_w, body.height);
    let right_rect = Rect::new(
        body.x + left_w,
        body.y,
        body.width.saturating_sub(left_w),
        body.height,
    );

    let mut row_rects = Vec::new();
    {
        let buf = frame.buffer_mut();
        let title = pick4(
            locale,
            "快速对局设置 · Quick Match Setup",
            "快速對局設定 · Quick Match Setup",
            "Quick Match Setup",
            "クイック対戦設定",
        );
        let li = render_ff9_panel(buf, left_rect, Some(title), true, theme);

        let seed_text = match setup.seed_override {
            Some(s) => format!("#{s}"),
            None => pick4(
                locale,
                "随机种子 (Random)",
                "隨機種子 (Random)",
                "Random Seed",
                "ランダムシード",
            )
            .to_string(),
        };
        let opp_val = if setup.opponent == OpponentKind::ExternalTmi {
            format!(
                "{} ({})",
                setup.opponent.label(locale),
                engine_p2.unwrap_or("none")
            )
        } else {
            setup.opponent.label(locale).to_string()
        };

        let rows: [(&str, String); 3] = [
            (
                pick4(locale, "对手类型", "對手類型", "Opponent", "対戦相手"),
                format!("◄  {opp_val}  ►"),
            ),
            (
                pick4(locale, "卡池强度", "卡池強度", "Card Pool", "カードプール"),
                format!("◄  {}  ►", setup.pool_tier.label(locale)),
            ),
            (
                pick4(locale, "牌局种子", "牌局種子", "Match Seed", "対戦シード"),
                format!("◄  {seed_text}  ►"),
            ),
        ];

        for (idx, (label, val)) in rows.iter().enumerate() {
            let y = li.y + 1 + (idx as u16) * 3;
            if y >= li.y + li.height {
                break;
            }
            let r = Rect::new(li.x, y, li.width, 2);
            row_rects.push(r);
            let selected = idx == setup.cursor;
            let bg = if selected {
                theme.select_bg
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
            let ptr = if selected { "☞ " } else { "   " };
            let fg = if selected {
                theme.select_fg
            } else {
                theme.text
            };
            draw_text_clipped(
                buf,
                r,
                r.x + 1,
                y,
                &format!("{ptr}{label}:  {val}"),
                Style::default().fg(fg).bg(bg).add_modifier(if selected {
                    Modifier::BOLD
                } else {
                    Modifier::empty()
                }),
            );
        }

        let tip_y = li.y + 11;
        if tip_y < li.y + li.height {
            draw_text_clipped(
                buf,
                li,
                li.x + 1,
                tip_y,
                pick4(
                    locale,
                    "提示：按 ←/→ 调节任意选项，按 [Enter] 或 [F5] 立即开赛！",
                    "提示：按 ←/→ 調整任意選項，按 [Enter] 或 [F5] 立即開賽！",
                    "Tip: Adjust with ←/→, then press [Enter] or [F5] anytime to START!",
                    "ヒント：←/→ で変更し、[Enter] または [F5] で即座に対戦開始！",
                ),
                Style::default()
                    .fg(theme.arrow_gold)
                    .bg(theme.panel_bg)
                    .add_modifier(Modifier::BOLD),
            );
        }

        if right_rect.width >= 24 && right_rect.height >= 12 {
            let r_title = pick4(
                locale,
                "对局简报与规则",
                "對局簡報與規則",
                "Match Briefing",
                "対戦ブリーフィング",
            );
            let ri = render_ff9_panel(buf, right_rect, Some(r_title), false, theme);
            let brief = wrap_text_width(
                setup.opponent.briefing(locale),
                ri.width.saturating_sub(2) as usize,
                4,
            );
            for (i, line) in brief.iter().enumerate() {
                draw_text_clipped(
                    buf,
                    ri,
                    ri.x + 1,
                    ri.y + i as u16,
                    line,
                    Style::default().fg(theme.text).bg(theme.panel_bg),
                );
            }
            let sym_on = matches!(
                setup.opponent,
                OpponentKind::Local2P | OpponentKind::ExternalTmi
            );
            let rule_y = ri.y + (brief.len() as u16) + 1;
            if rule_y + 2 < ri.y + ri.height {
                draw_text_clipped(
                    buf,
                    ri,
                    ri.x + 1,
                    rule_y,
                    pick4(
                        locale,
                        "▸ 基准：2000 PS1 原版 4×4 棋盘 + 0..6 随机石墩",
                        "▸ 基準：2000 PS1 原版 4×4 棋盤 + 0..6 隨機石墩",
                        "▸ Rules: Authentic 2000 PS1 4×4 + 0..6 random blocks",
                        "▸ ルール：PS1原作 4×4盤面 + ランダム石柱",
                    ),
                    Style::default().fg(theme.text_dim).bg(theme.panel_bg),
                );
                draw_text_clipped(
                    buf,
                    ri,
                    ri.x + 1,
                    rule_y + 1,
                    if sym_on {
                        pick4(
                            locale,
                            "▸ 对称多目标选择：已开启（红蓝双方均可手动选靶）",
                            "▸ 對稱多目標選擇：已開啟（紅藍雙方均可手動選靶）",
                            "▸ Symmetric target select: ON (both sides choose)",
                            "▸ 対称ターゲット選択：オン（両陣営とも選択可）",
                        )
                    } else {
                        pick4(
                            locale,
                            "▸ 信息隔离：AI 严格读取 BotView（绝不偷看暗牌）",
                            "▸ 資訊隔離：AI 嚴格讀取 BotView（絕不偷看暗牌）",
                            "▸ Anti-cheat: AI reads strictly isolated BotView",
                            "▸ 公正設計：AIはBotViewのみ参照（不正透視なし）",
                        )
                    },
                    Style::default().fg(theme.ok).bg(theme.panel_bg),
                );

                let card_y = rule_y + 3;
                let avail_h = (ri.y + ri.height).saturating_sub(card_y);
                if avail_h >= 8 {
                    let sid = match setup.pool_tier {
                        QuickPoolTier::Starter => 0,
                        QuickPoolTier::Standard => 63,
                        QuickPoolTier::AllGaia => 65,
                    };
                    let code = data
                        .cards
                        .get(sid)
                        .map(|s| s.instantiate(Arrows(0b1111_0101)).display_code())
                        .unwrap_or_else(|| "0P00".into());
                    let ch = avail_h.min(16);
                    let cw = (ch * 8 / 5).min(ri.width.saturating_sub(2)).max(12);
                    let cx = ri.x + ri.width.saturating_sub(cw) / 2;
                    render_showcase_card(
                        buf,
                        Rect::new(cx, card_y, cw, ch),
                        sid,
                        Arrows(0b1111_0101),
                        &code,
                        if setup.opponent == OpponentKind::Local2P {
                            CardBackdrop::Red
                        } else {
                            CardBackdrop::Blue
                        },
                        Some(Owner::Player),
                        data,
                        sprites,
                        locale,
                        theme,
                        graphics_mode,
                    );
                }
            }
        }
    }

    let footer_specs = [
        ButtonSpec::new(
            pick4(
                locale,
                "[Enter/F5] ★ 开始对局",
                "[Enter/F5] ★ 開始對局",
                "[Enter/F5] ★ Start Match",
                "[Enter/F5] ★ 対戦開始",
            ),
            theme.ok,
        ),
        ButtonSpec::new(
            pick4(
                locale,
                "[←/→] 调节选项",
                "[←/→] 調整選項",
                "[←/→] Adjust",
                "[←/→] 変更",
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
        &footer_specs,
        0,
        true,
        ButtonOrientation::Horizontal,
        1,
        theme,
        glyphs,
    );

    SetupRenderOut {
        row_rects,
        footer_buttons,
    }
}

pub struct SettingsRenderOut {
    pub row_rects: Vec<HitRect>,
    pub footer_buttons: Vec<HitRect>,
}

/// Full two-column System Settings with live theme swatch preview & gamepad status.
#[allow(clippy::too_many_arguments)]
pub fn render_settings(
    frame: &mut Frame,
    area: Rect,
    cursor: usize,
    locale: Locale,
    theme_id: ThemeId,
    theme: &ThemePalette,
    graphics_mode: GraphicsMode,
    anim_speed: AnimSpeed,
    prompt_style: GamepadPromptStyle,
    swap_confirm_cancel: bool,
    connected_gamepad: Option<&str>,
    data: &Data,
    sprites: &Sprites,
    glyphs: &PromptGlyphs,
) -> SettingsRenderOut {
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

    let left_w = (body.width * 54 / 100).clamp(38, 66).min(body.width);
    let left_rect = Rect::new(body.x, body.y, left_w, body.height);
    let right_rect = Rect::new(
        body.x + left_w,
        body.y,
        body.width.saturating_sub(left_w),
        body.height,
    );

    let mut row_rects = Vec::new();
    {
        let buf = frame.buffer_mut();
        let title = pick4(
            locale,
            "系统偏好设置 · System Settings",
            "系統偏好設定 · System Settings",
            "System Settings",
            "システム設定",
        );
        let li = render_ff9_panel(buf, left_rect, Some(title), true, theme);

        let swap_lbl = if swap_confirm_cancel {
            pick4(
                locale,
                "开启 (○/A 确认)",
                "開啟 (○/A 確認)",
                "On (Swapped)",
                "オン (入替)",
            )
        } else {
            pick4(
                locale,
                "关闭 (默认)",
                "關閉 (預設)",
                "Off (Default)",
                "オフ (標準)",
            )
        };

        let rows: [(&str, String); 7] = [
            (
                pick4(locale, "界面语言", "介面語言", "Language", "言語"),
                format!("◄  {}  ►", locale.native_name()),
            ),
            (
                pick4(
                    locale,
                    "盖亚主题 (7套)",
                    "蓋亞主題 (7套)",
                    "Gaia Theme (7)",
                    "テーマ (7種)",
                ),
                format!("◄  {}  ►", theme_id.label(locale)),
            ),
            (
                pick4(
                    locale,
                    "画面渲染模式",
                    "畫面渲染模式",
                    "Graphics Mode",
                    "描画モード",
                ),
                format!("◄  {}  ►", graphics_mode.label(locale)),
            ),
            (
                pick4(
                    locale,
                    "战斗演出速度",
                    "戰鬥演出速度",
                    "Animation Speed",
                    "演出速度",
                ),
                format!("◄  {}  ►", anim_speed.label(locale)),
            ),
            (
                pick4(
                    locale,
                    "手柄图标风格",
                    "手把圖示風格",
                    "Gamepad Prompts",
                    "コントローラ表示",
                ),
                format!("◄  {}  ►", prompt_style.label(locale)),
            ),
            (
                pick4(
                    locale,
                    "互换手柄确认/取消",
                    "互換手把確認/取消",
                    "Swap Confirm/Cancel",
                    "決定/キャンセル入替",
                ),
                format!("◄  {swap_lbl}  ►"),
            ),
            (
                pick4(
                    locale,
                    "重置全部本地设置与存档...",
                    "重設全部本地設定與存檔...",
                    "Reset All Local Settings & Saves...",
                    "設定とセーブを初期化...",
                ),
                String::new(),
            ),
        ];

        let row_step: u16 = if li.height >= 16 { 2 } else { 1 };
        for (idx, (label, val)) in rows.iter().enumerate() {
            let y = li.y + 1 + (idx as u16) * row_step;
            if y >= li.y + li.height {
                break;
            }
            let r = Rect::new(li.x, y, li.width, 1);
            row_rects.push(r);
            let selected = idx == cursor;
            let bg = if selected {
                theme.select_bg
            } else {
                theme.panel_bg
            };
            let fg = if idx == 6 {
                theme.danger
            } else if selected {
                theme.select_fg
            } else {
                theme.text
            };
            let st = Style::default().fg(fg).bg(bg).add_modifier(if selected {
                Modifier::BOLD
            } else {
                Modifier::empty()
            });
            for x in r.x..(r.x + r.width) {
                buf[(x, y)].set_symbol(" ").set_style(st);
            }
            let ptr = if selected { "☞ " } else { "   " };
            let line = if val.is_empty() {
                format!("{ptr}{label}")
            } else {
                format!("{ptr}{label}:  {val}")
            };
            draw_text_clipped(buf, r, r.x + 1, y, &line, st);
        }

        if right_rect.width >= 24 && right_rect.height >= 12 {
            let r_title = format!(
                "{} · {}",
                pick4(
                    locale,
                    "实时主题预览",
                    "即時主題預覽",
                    "Live Theme Preview",
                    "テーマプレビュー"
                ),
                theme_id.label(locale)
            );
            let ri = render_ff9_panel(buf, right_rect, Some(&r_title), false, theme);

            let swatch_h = 3u16.min(ri.height);
            let half_w = ri.width.saturating_sub(3) / 2;
            if half_w >= 6 && swatch_h >= 2 {
                let blue_sw = Rect::new(ri.x + 1, ri.y, half_w, swatch_h);
                let red_sw = Rect::new(ri.x + 2 + half_w, ri.y, half_w, swatch_h);
                fill_backdrop(buf, blue_sw, CardBackdrop::Blue, theme);
                fill_backdrop(buf, red_sw, CardBackdrop::Red, theme);
                draw_centered_text(
                    buf,
                    blue_sw,
                    blue_sw.y + swatch_h / 2,
                    "■ BLUE",
                    Style::default()
                        .fg(theme.text)
                        .bg(theme.blue_dark)
                        .add_modifier(Modifier::BOLD),
                );
                draw_centered_text(
                    buf,
                    red_sw,
                    red_sw.y + swatch_h / 2,
                    "◆ RED",
                    Style::default()
                        .fg(theme.text)
                        .bg(theme.red_dark)
                        .add_modifier(Modifier::BOLD),
                );
            }

            let card_y = ri.y + swatch_h + 1;
            let pad_lines = 3u16;
            let avail_h = (ri.y + ri.height).saturating_sub(card_y + pad_lines);
            if avail_h >= 7 {
                let ch = avail_h.min(14);
                let cw = (ch * 8 / 5).min(ri.width.saturating_sub(2)).max(12);
                let cx = ri.x + ri.width.saturating_sub(cw) / 2;
                let code = data
                    .cards
                    .get(65)
                    .map(|s| s.instantiate(Arrows(0b1111_1111)).display_code())
                    .unwrap_or_else(|| "CX95".into());
                render_showcase_card(
                    buf,
                    Rect::new(cx, card_y, cw, ch),
                    65,
                    Arrows(0b1111_1111),
                    &code,
                    CardBackdrop::Blue,
                    Some(Owner::Player),
                    data,
                    sprites,
                    locale,
                    theme,
                    graphics_mode,
                );
            }

            let pad_y = ri.y + ri.height.saturating_sub(2);
            let pad_info = match connected_gamepad {
                Some(name) => format!("Gamepad: {name}"),
                None => pick4(
                    locale,
                    "手柄：待连接（支持热插拔 Xbox/PS/Switch/HID）",
                    "手把：待連接（支援熱插拔 Xbox/PS/Switch/HID）",
                    "Gamepad: Ready (hot-plug Xbox/PS/Switch/HID)",
                    "ゲームパッド：待機中（ホットプラグ対応）",
                )
                .to_string(),
            };
            draw_text_clipped(
                buf,
                ri,
                ri.x + 1,
                pad_y,
                &pad_info,
                Style::default().fg(theme.accent).bg(theme.panel_bg),
            );
            draw_text_clipped(
                buf,
                ri,
                ri.x + 1,
                pad_y + 1,
                pick4(
                    locale,
                    "DECSET 1004 失焦隔离已启用 · 原子存档",
                    "DECSET 1004 失焦隔離已啟用 · 原子存檔",
                    "DECSET 1004 focus isolation active · Atomic save",
                    "DECSET 1004 フォーカス隔離有効 · 安全保存",
                ),
                Style::default().fg(theme.text_dim).bg(theme.panel_bg),
            );
        }
    }

    let footer_specs = [
        ButtonSpec::new(
            pick4(
                locale,
                "[←/→] 切换选项",
                "[←/→] 切換選項",
                "[←/→] Change",
                "[←/→] 変更",
            ),
            theme.accent,
        ),
        ButtonSpec::new(
            pick4(
                locale,
                "[Enter] 确认",
                "[Enter] 確認",
                "[Enter] Confirm",
                "[Enter] 決定",
            ),
            theme.ok,
        ),
        ButtonSpec::new(
            pick4(
                locale,
                "[Esc] 保存并返回",
                "[Esc] 儲存並返回",
                "[Esc] Save & Back",
                "[Esc] 保存して戻る",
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

    SettingsRenderOut {
        row_rects,
        footer_buttons,
    }
}

/// Simple CJK-aware greedy line wrapper for panel briefings.
pub fn wrap_text_width(text: &str, max_w: usize, max_lines: usize) -> Vec<String> {
    use unicode_width::UnicodeWidthChar;
    if max_w == 0 || max_lines == 0 {
        return Vec::new();
    }
    let mut lines = Vec::new();
    let mut cur = String::new();
    let mut cur_w = 0usize;
    for ch in text.chars() {
        if ch == '\n' {
            lines.push(std::mem::take(&mut cur));
            cur_w = 0;
            if lines.len() >= max_lines {
                return lines;
            }
            continue;
        }
        let cw = ch.width().unwrap_or(0);
        if cur_w + cw > max_w {
            lines.push(std::mem::take(&mut cur));
            cur_w = 0;
            if lines.len() >= max_lines {
                return lines;
            }
            if ch == ' ' {
                continue;
            }
        }
        cur.push(ch);
        cur_w += cw;
    }
    if !cur.is_empty() && lines.len() < max_lines {
        lines.push(cur);
    }
    lines
}
