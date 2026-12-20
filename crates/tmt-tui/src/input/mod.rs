// SPDX-License-Identifier: GPL-3.0-only
//! Unified semantic input layer (`InputAction`), customizable keyboard/gamepad bindings
//! (`ControlConfig`), animation speed presets (`AnimSpeed`), and native multi-protocol
//! gamepad polling (`gilrs` + Windows `winmm.dll` companion driver).

pub mod gamepad;
pub mod prompts;
#[cfg(windows)]
mod winmm;

pub use prompts::{ActiveInputDevice, PromptGlyphs};

use crate::data::{Locale, pick4};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Semantic gameplay & navigation actions decoupled from physical keyboard/mouse/gamepad hardware.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[allow(dead_code)]
pub enum InputAction {
    MoveUp,
    MoveDown,
    MoveLeft,
    MoveRight,
    Confirm,
    Cancel,
    InspectBoard,
    ToggleRenderMode,
    NextTab,
    PrevTab,
    NextTheme,
    NextLocale,
    HotReloadAssets,
    Help,
    Quit,
    QuickStart,
    ToggleFilter,
    AutoFill,
    SortCycle,
    PagePrev,
    PageNext,
    SelectSlot(usize),
}

/// Core actions exposed in System Settings for keyboard & gamepad rebinding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RebindableAction {
    MoveUp,
    MoveDown,
    MoveLeft,
    MoveRight,
    Confirm,
    Cancel,
    InspectBoard,
    ToggleRenderMode,
    Help,
}

impl RebindableAction {
    #[allow(dead_code)]
    pub const ALL: [RebindableAction; 9] = [
        RebindableAction::MoveUp,
        RebindableAction::MoveDown,
        RebindableAction::MoveLeft,
        RebindableAction::MoveRight,
        RebindableAction::Confirm,
        RebindableAction::Cancel,
        RebindableAction::InspectBoard,
        RebindableAction::ToggleRenderMode,
        RebindableAction::Help,
    ];

    pub const fn to_input_action(self) -> InputAction {
        match self {
            RebindableAction::MoveUp => InputAction::MoveUp,
            RebindableAction::MoveDown => InputAction::MoveDown,
            RebindableAction::MoveLeft => InputAction::MoveLeft,
            RebindableAction::MoveRight => InputAction::MoveRight,
            RebindableAction::Confirm => InputAction::Confirm,
            RebindableAction::Cancel => InputAction::Cancel,
            RebindableAction::InspectBoard => InputAction::InspectBoard,
            RebindableAction::ToggleRenderMode => InputAction::ToggleRenderMode,
            RebindableAction::Help => InputAction::Help,
        }
    }

    #[allow(dead_code)]
    pub const fn label(self, locale: Locale) -> &'static str {
        match self {
            RebindableAction::MoveUp => {
                pick4(locale, "上移光标", "上移游標", "Move Up", "上へ移動")
            }
            RebindableAction::MoveDown => {
                pick4(locale, "下移光标", "下移游標", "Move Down", "下へ移動")
            }
            RebindableAction::MoveLeft => {
                pick4(locale, "左移光标", "左移游標", "Move Left", "左へ移動")
            }
            RebindableAction::MoveRight => {
                pick4(locale, "右移光标", "右移游標", "Move Right", "右へ移動")
            }
            RebindableAction::Confirm => pick4(
                locale,
                "确认 / 选牌 / 落子",
                "確認 / 選牌 / 落子",
                "Confirm / Select / Place",
                "決定 / 選択 / 配置",
            ),
            RebindableAction::Cancel => pick4(
                locale,
                "取消 / 返回",
                "取消 / 返回",
                "Cancel / Back",
                "キャンセル / 戻る",
            ),
            RebindableAction::InspectBoard => pick4(
                locale,
                "检视棋盘 / 卡牌详情",
                "檢視棋盤 / 卡牌詳情",
                "Inspect Board / Card",
                "盤面確認 / カード詳細",
            ),
            RebindableAction::ToggleRenderMode => pick4(
                locale,
                "切换像素 / 字符渲染",
                "切換像素 / 字元渲染",
                "Toggle Pixel / Text Mode",
                "ピクセル / 文字切替",
            ),
            RebindableAction::Help => pick4(
                locale,
                "帮助 / 按键说明",
                "說明 / 按鍵指南",
                "Help / Controls",
                "ヘルプ / 操作一覧",
            ),
        }
    }
}

/// Serializable keyboard binding token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", content = "val", rename_all = "snake_case")]
pub enum KeyToken {
    Up,
    Down,
    Left,
    Right,
    Enter,
    Space,
    Esc,
    Backspace,
    Tab,
    F(u8),
    Char(char),
}

impl KeyToken {
    pub fn from_key_code(code: KeyCode) -> Option<Self> {
        match code {
            KeyCode::Up => Some(KeyToken::Up),
            KeyCode::Down => Some(KeyToken::Down),
            KeyCode::Left => Some(KeyToken::Left),
            KeyCode::Right => Some(KeyToken::Right),
            KeyCode::Enter => Some(KeyToken::Enter),
            KeyCode::Char(' ') => Some(KeyToken::Space),
            KeyCode::Esc => Some(KeyToken::Esc),
            KeyCode::Backspace => Some(KeyToken::Backspace),
            KeyCode::Tab => Some(KeyToken::Tab),
            KeyCode::F(n) if (1..=12).contains(&n) => Some(KeyToken::F(n)),
            KeyCode::Char(c) if !c.is_control() => Some(KeyToken::Char(c.to_ascii_lowercase())),
            _ => None,
        }
    }

    pub fn label(self) -> String {
        match self {
            KeyToken::Up => "↑".into(),
            KeyToken::Down => "↓".into(),
            KeyToken::Left => "←".into(),
            KeyToken::Right => "→".into(),
            KeyToken::Enter => "Enter".into(),
            KeyToken::Space => "Space".into(),
            KeyToken::Esc => "Esc".into(),
            KeyToken::Backspace => "Bksp".into(),
            KeyToken::Tab => "Tab".into(),
            KeyToken::F(n) => format!("F{n}"),
            KeyToken::Char(c) => c.to_ascii_uppercase().to_string(),
        }
    }
}

/// Logical gamepad button normalized across Xbox (XInput), DualShock/DualSense, Switch Pro,
/// and generic DirectInput/HID devices.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GamepadButtonToken {
    South,
    East,
    West,
    North,
    DPadUp,
    DPadDown,
    DPadLeft,
    DPadRight,
    LeftBumper,
    RightBumper,
    Start,
    Select,
}

impl GamepadButtonToken {
    pub const fn label(self, style: GamepadPromptStyle) -> &'static str {
        let resolved = match style {
            GamepadPromptStyle::Auto => GamepadPromptStyle::Xbox,
            other => other,
        };
        match (resolved, self) {
            (GamepadPromptStyle::PlayStation, GamepadButtonToken::South) => "×",
            (GamepadPromptStyle::PlayStation, GamepadButtonToken::East) => "○",
            (GamepadPromptStyle::PlayStation, GamepadButtonToken::West) => "□",
            (GamepadPromptStyle::PlayStation, GamepadButtonToken::North) => "△",
            (GamepadPromptStyle::PlayStation, GamepadButtonToken::LeftBumper) => "L1",
            (GamepadPromptStyle::PlayStation, GamepadButtonToken::RightBumper) => "R1",
            (GamepadPromptStyle::PlayStation, GamepadButtonToken::Start) => "Opt",
            (GamepadPromptStyle::PlayStation, GamepadButtonToken::Select) => "Share",
            (GamepadPromptStyle::Switch, GamepadButtonToken::South) => "B",
            (GamepadPromptStyle::Switch, GamepadButtonToken::East) => "A",
            (GamepadPromptStyle::Switch, GamepadButtonToken::West) => "Y",
            (GamepadPromptStyle::Switch, GamepadButtonToken::North) => "X",
            (GamepadPromptStyle::Switch, GamepadButtonToken::LeftBumper) => "L",
            (GamepadPromptStyle::Switch, GamepadButtonToken::RightBumper) => "R",
            (GamepadPromptStyle::Switch, GamepadButtonToken::Start) => "+",
            (GamepadPromptStyle::Switch, GamepadButtonToken::Select) => "-",
            (_, GamepadButtonToken::South) => "A",
            (_, GamepadButtonToken::East) => "B",
            (_, GamepadButtonToken::West) => "X",
            (_, GamepadButtonToken::North) => "Y",
            (_, GamepadButtonToken::LeftBumper) => "LB",
            (_, GamepadButtonToken::RightBumper) => "RB",
            (_, GamepadButtonToken::Start) => "Menu",
            (_, GamepadButtonToken::Select) => "View",
            (_, GamepadButtonToken::DPadUp) => "D-Up",
            (_, GamepadButtonToken::DPadDown) => "D-Dn",
            (_, GamepadButtonToken::DPadLeft) => "D-Lt",
            (_, GamepadButtonToken::DPadRight) => "D-Rt",
        }
    }
}

/// On-screen gamepad glyph family selector.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GamepadPromptStyle {
    #[default]
    Auto,
    Xbox,
    PlayStation,
    Switch,
}

impl GamepadPromptStyle {
    pub const fn next(self) -> Self {
        match self {
            Self::Auto => Self::Xbox,
            Self::Xbox => Self::PlayStation,
            Self::PlayStation => Self::Switch,
            Self::Switch => Self::Auto,
        }
    }

    pub const fn prev(self) -> Self {
        match self {
            Self::Auto => Self::Switch,
            Self::Xbox => Self::Auto,
            Self::PlayStation => Self::Xbox,
            Self::Switch => Self::PlayStation,
        }
    }

    pub const fn label(self, locale: Locale) -> &'static str {
        match self {
            Self::Auto => pick4(locale, "自动检测", "自動偵測", "Auto", "自動検出"),
            Self::Xbox => "Xbox (A/B/X/Y)",
            Self::PlayStation => "PlayStation (×/○/□/△)",
            Self::Switch => "Switch (B/A/Y/X)",
        }
    }
}

/// Match presentation animation speed preset (`docs/06` §5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnimSpeed {
    #[default]
    Normal,
    Fast,
    Instant,
}

impl AnimSpeed {
    pub const fn next(self) -> Self {
        match self {
            Self::Normal => Self::Fast,
            Self::Fast => Self::Instant,
            Self::Instant => Self::Normal,
        }
    }

    pub const fn prev(self) -> Self {
        match self {
            Self::Normal => Self::Instant,
            Self::Fast => Self::Normal,
            Self::Instant => Self::Fast,
        }
    }

    pub const fn scale_ms(self, base_ms: u64) -> u64 {
        match self {
            Self::Normal => base_ms,
            Self::Fast => base_ms / 2,
            Self::Instant => 0,
        }
    }

    pub const fn label(self, locale: Locale) -> &'static str {
        match self {
            Self::Normal => pick4(locale, "标准 Normal", "標準 Normal", "Normal", "標準"),
            Self::Fast => pick4(locale, "快速 Fast", "快速 Fast", "Fast", "高速"),
            Self::Instant => pick4(locale, "瞬时 Instant", "瞬時 Instant", "Instant", "即時"),
        }
    }
}

/// Customizable keyboard and gamepad bindings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControlConfig {
    pub key_bindings: BTreeMap<RebindableAction, Vec<KeyToken>>,
    pub gamepad_bindings: BTreeMap<RebindableAction, GamepadButtonToken>,
    pub prompt_style: GamepadPromptStyle,
    pub swap_confirm_cancel: bool,
}

impl Default for ControlConfig {
    fn default() -> Self {
        let mut key_bindings = BTreeMap::new();
        key_bindings.insert(
            RebindableAction::MoveUp,
            vec![KeyToken::Up, KeyToken::Char('w'), KeyToken::Char('k')],
        );
        key_bindings.insert(
            RebindableAction::MoveDown,
            vec![KeyToken::Down, KeyToken::Char('s'), KeyToken::Char('j')],
        );
        key_bindings.insert(
            RebindableAction::MoveLeft,
            vec![KeyToken::Left, KeyToken::Char('a'), KeyToken::Char('h')],
        );
        key_bindings.insert(
            RebindableAction::MoveRight,
            vec![KeyToken::Right, KeyToken::Char('d'), KeyToken::Char('l')],
        );
        key_bindings.insert(
            RebindableAction::Confirm,
            vec![KeyToken::Enter, KeyToken::Space, KeyToken::Char('z')],
        );
        key_bindings.insert(
            RebindableAction::Cancel,
            vec![KeyToken::Esc, KeyToken::Backspace, KeyToken::Char('x')],
        );
        key_bindings.insert(
            RebindableAction::InspectBoard,
            vec![KeyToken::Char('i'), KeyToken::Tab],
        );
        key_bindings.insert(
            RebindableAction::ToggleRenderMode,
            vec![KeyToken::Char('m')],
        );
        key_bindings.insert(
            RebindableAction::Help,
            vec![KeyToken::Char('?'), KeyToken::F(1)],
        );

        let mut gamepad_bindings = BTreeMap::new();
        gamepad_bindings.insert(RebindableAction::MoveUp, GamepadButtonToken::DPadUp);
        gamepad_bindings.insert(RebindableAction::MoveDown, GamepadButtonToken::DPadDown);
        gamepad_bindings.insert(RebindableAction::MoveLeft, GamepadButtonToken::DPadLeft);
        gamepad_bindings.insert(RebindableAction::MoveRight, GamepadButtonToken::DPadRight);
        gamepad_bindings.insert(RebindableAction::Confirm, GamepadButtonToken::South);
        gamepad_bindings.insert(RebindableAction::Cancel, GamepadButtonToken::East);
        gamepad_bindings.insert(RebindableAction::InspectBoard, GamepadButtonToken::West);
        gamepad_bindings.insert(
            RebindableAction::ToggleRenderMode,
            GamepadButtonToken::North,
        );
        gamepad_bindings.insert(RebindableAction::Help, GamepadButtonToken::Start);

        Self {
            key_bindings,
            gamepad_bindings,
            prompt_style: GamepadPromptStyle::Auto,
            swap_confirm_cancel: false,
        }
    }
}

impl ControlConfig {
    pub fn first_key_label(&self, action: RebindableAction) -> String {
        self.key_bindings
            .get(&action)
            .and_then(|v| v.first())
            .map(|k| k.label())
            .unwrap_or_else(|| "?".into())
    }

    pub fn effective_gamepad_button(&self, action: RebindableAction) -> GamepadButtonToken {
        let base = self
            .gamepad_bindings
            .get(&action)
            .copied()
            .unwrap_or(GamepadButtonToken::South);
        if self.swap_confirm_cancel {
            match action {
                RebindableAction::Confirm => self
                    .gamepad_bindings
                    .get(&RebindableAction::Cancel)
                    .copied()
                    .unwrap_or(GamepadButtonToken::East),
                RebindableAction::Cancel => self
                    .gamepad_bindings
                    .get(&RebindableAction::Confirm)
                    .copied()
                    .unwrap_or(GamepadButtonToken::South),
                _ => base,
            }
        } else {
            base
        }
    }

    pub fn gamepad_label(
        &self,
        action: RebindableAction,
        style: GamepadPromptStyle,
    ) -> &'static str {
        self.effective_gamepad_button(action).label(style)
    }

    /// Map a crossterm `KeyEvent` into a semantic `InputAction`.
    pub fn map_key_event(&self, ev: KeyEvent) -> Option<InputAction> {
        if ev.modifiers.contains(KeyModifiers::CONTROL) {
            match ev.code {
                KeyCode::Char('c') | KeyCode::Char('C') => return Some(InputAction::Quit),
                KeyCode::Char('r') | KeyCode::Char('R') => {
                    return Some(InputAction::HotReloadAssets);
                }
                _ => {}
            }
        }

        // Fixed global shortcuts
        match ev.code {
            KeyCode::Char('1') => return Some(InputAction::SelectSlot(0)),
            KeyCode::Char('2') => return Some(InputAction::SelectSlot(1)),
            KeyCode::Char('3') => return Some(InputAction::SelectSlot(2)),
            KeyCode::Char('4') => return Some(InputAction::SelectSlot(3)),
            KeyCode::Char('5') => return Some(InputAction::SelectSlot(4)),
            KeyCode::Char('[') => return Some(InputAction::PrevTab),
            KeyCode::Char(']') => return Some(InputAction::NextTab),
            KeyCode::PageUp => return Some(InputAction::PagePrev),
            KeyCode::PageDown => return Some(InputAction::PageNext),
            KeyCode::F(5) => return Some(InputAction::QuickStart),
            KeyCode::Char('t') | KeyCode::Char('T') => return Some(InputAction::NextTheme),
            KeyCode::Char('l') | KeyCode::Char('L') if ev.modifiers.contains(KeyModifiers::ALT) => {
                return Some(InputAction::NextLocale);
            }
            KeyCode::Char('f') | KeyCode::Char('F') => return Some(InputAction::ToggleFilter),
            KeyCode::Char('g') | KeyCode::Char('G') => return Some(InputAction::NextLocale),
            KeyCode::Char('o') | KeyCode::Char('O') => return Some(InputAction::SortCycle),
            KeyCode::Char('e') | KeyCode::Char('E') => return Some(InputAction::PageNext),
            KeyCode::Char('q') | KeyCode::Char('Q') => return Some(InputAction::Quit),
            _ => {}
        }

        let token = KeyToken::from_key_code(ev.code)?;
        for (&action, keys) in &self.key_bindings {
            if keys.contains(&token) {
                return Some(action.to_input_action());
            }
        }
        None
    }

    /// Map a normalized gamepad button token into a semantic `InputAction`.
    pub fn map_gamepad_button(&self, tok: GamepadButtonToken) -> Option<InputAction> {
        match tok {
            GamepadButtonToken::LeftBumper => return Some(InputAction::PrevTab),
            GamepadButtonToken::RightBumper => return Some(InputAction::NextTab),
            GamepadButtonToken::Select => return Some(InputAction::NextTheme),
            _ => {}
        }
        for &action in &RebindableAction::ALL {
            if self.effective_gamepad_button(action) == tok {
                return Some(action.to_input_action());
            }
        }
        None
    }
}
