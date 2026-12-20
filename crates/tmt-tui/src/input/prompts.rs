// SPDX-License-Identifier: GPL-3.0-only
//! Centralized dynamic input-device & keybind prompt glyph engine (`input/prompts.rs`).

use super::{ControlConfig, GamepadButtonToken, GamepadPromptStyle, RebindableAction};
use crate::data::{Locale, pick4};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ActiveInputDevice {
    #[default]
    KeyboardMouse,
    Gamepad,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromptGlyphs {
    device: ActiveInputDevice,
    style: GamepadPromptStyle,
    locale: Locale,
    confirm: String,
    cancel: String,
    inspect: String,
    render_mode: String,
    help: String,
    prev_next_tab: String,
    theme: String,
    dir_ud: String,
    dir_lr: String,
    dir_all: String,
}

#[allow(dead_code)]
impl PromptGlyphs {
    pub fn resolve(
        device: ActiveInputDevice,
        controls: &ControlConfig,
        detected_style: GamepadPromptStyle,
        locale: Locale,
    ) -> Self {
        let style = match controls.prompt_style {
            GamepadPromptStyle::Auto => match detected_style {
                GamepadPromptStyle::Auto => GamepadPromptStyle::Xbox,
                other => other,
            },
            explicit => explicit,
        };

        match device {
            ActiveInputDevice::KeyboardMouse => {
                let up = controls.first_key_label(RebindableAction::MoveUp);
                let dn = controls.first_key_label(RebindableAction::MoveDown);
                let lt = controls.first_key_label(RebindableAction::MoveLeft);
                let rt = controls.first_key_label(RebindableAction::MoveRight);

                let dir_ud = if up == "↑" && dn == "↓" {
                    match locale {
                        Locale::En => "[Up/Dn]".into(),
                        _ => "[↑/↓]".into(),
                    }
                } else {
                    format!("[{up}/{dn}]")
                };
                let dir_lr = if lt == "←" && rt == "→" {
                    match locale {
                        Locale::En => "[Lt/Rt]".into(),
                        _ => "[←/→]".into(),
                    }
                } else {
                    format!("[{lt}/{rt}]")
                };

                Self {
                    device,
                    style,
                    locale,
                    confirm: format!("[{}]", controls.first_key_label(RebindableAction::Confirm)),
                    cancel: format!("[{}]", controls.first_key_label(RebindableAction::Cancel)),
                    inspect: format!(
                        "[{}]",
                        controls.first_key_label(RebindableAction::InspectBoard)
                    ),
                    render_mode: format!(
                        "[{}]",
                        controls.first_key_label(RebindableAction::ToggleRenderMode)
                    ),
                    help: format!("[{}]", controls.first_key_label(RebindableAction::Help)),
                    prev_next_tab: "[ [/] ]".into(),
                    theme: "[T]".into(),
                    dir_ud,
                    dir_lr,
                    dir_all: pick4(locale, "[方向键]", "[方向鍵]", "[Arrows]", "[矢印]").into(),
                }
            }
            ActiveInputDevice::Gamepad => {
                let lb = GamepadButtonToken::LeftBumper.label(style);
                let rb = GamepadButtonToken::RightBumper.label(style);
                let sel = GamepadButtonToken::Select.label(style);
                Self {
                    device,
                    style,
                    locale,
                    confirm: format!(
                        "[{}]",
                        controls.gamepad_label(RebindableAction::Confirm, style)
                    ),
                    cancel: format!(
                        "[{}]",
                        controls.gamepad_label(RebindableAction::Cancel, style)
                    ),
                    inspect: format!(
                        "[{}]",
                        controls.gamepad_label(RebindableAction::InspectBoard, style)
                    ),
                    render_mode: format!(
                        "[{}]",
                        controls.gamepad_label(RebindableAction::ToggleRenderMode, style)
                    ),
                    help: format!(
                        "[{}]",
                        controls.gamepad_label(RebindableAction::Help, style)
                    ),
                    prev_next_tab: format!("[{lb}/{rb}]"),
                    theme: format!("[{sel}]"),
                    dir_ud: "[↕]".into(),
                    dir_lr: "[↔]".into(),
                    dir_all: pick4(locale, "[十字键]", "[十字鍵]", "[D-Pad]", "[十字キー]").into(),
                }
            }
        }
    }

    pub const fn is_gamepad(&self) -> bool {
        matches!(self.device, ActiveInputDevice::Gamepad)
    }

    pub const fn device(&self) -> ActiveInputDevice {
        self.device
    }

    pub const fn style(&self) -> GamepadPromptStyle {
        self.style
    }

    pub fn confirm(&self) -> &str {
        &self.confirm
    }

    pub fn cancel(&self) -> &str {
        &self.cancel
    }

    pub fn inspect(&self) -> &str {
        &self.inspect
    }

    pub fn render_mode(&self) -> &str {
        &self.render_mode
    }

    pub fn help(&self) -> &str {
        &self.help
    }

    pub fn prev_next_tab(&self) -> &str {
        &self.prev_next_tab
    }

    pub fn theme(&self) -> &str {
        &self.theme
    }

    pub fn dir_ud(&self) -> &str {
        &self.dir_ud
    }

    pub fn dir_lr(&self) -> &str {
        &self.dir_lr
    }

    pub fn dir_all(&self) -> &str {
        &self.dir_all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompts_adapt_across_keyboard_and_gamepads() {
        let mut cfg = ControlConfig::default();
        let kb = PromptGlyphs::resolve(
            ActiveInputDevice::KeyboardMouse,
            &cfg,
            GamepadPromptStyle::Xbox,
            Locale::En,
        );
        assert_eq!(kb.confirm(), "[Enter]");
        assert_eq!(kb.cancel(), "[Esc]");

        let ps = PromptGlyphs::resolve(
            ActiveInputDevice::Gamepad,
            &cfg,
            GamepadPromptStyle::PlayStation,
            Locale::Ja,
        );
        assert_eq!(ps.confirm(), "[×]");
        assert_eq!(ps.cancel(), "[○]");

        cfg.swap_confirm_cancel = true;
        let ps_swap = PromptGlyphs::resolve(
            ActiveInputDevice::Gamepad,
            &cfg,
            GamepadPromptStyle::PlayStation,
            Locale::Ja,
        );
        assert_eq!(ps_swap.confirm(), "[○]");
        assert_eq!(ps_swap.cancel(), "[×]");
    }
}
