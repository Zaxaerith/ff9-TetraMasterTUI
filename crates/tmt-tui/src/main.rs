// SPDX-License-Identifier: GPL-3.0-only
//! Tetra Master TUI (`tmt`) binary entry point:
//! - Full CLI (`--lang`, `--theme`, `--engine-p2`, `--assets-dir`, `--save-dir`,
//!   `--original-art-only`, `--preview`, `-V/--version`, `-h/--help`)
//! - Raw Mode + Alternate Screen + Mouse Capture + DECSET 1004 Focus Change isolation
//! - Panic Hook restoring terminal state cleanly on unexpected unwinds
//! - Non-blocking 30fps frame-driven main loop (zero `thread::sleep`)

mod app;
mod data;
mod input;
mod presenter;
mod preview_stage;
mod renderer;
mod storage;
mod theme;
mod tmi_client;
mod widgets;

mod embedded {
    include!(concat!(env!("OUT_DIR"), "/embedded_px3.rs"));
}

use app::App;
use crossterm::{
    event::{
        self, DisableFocusChange, DisableMouseCapture, EnableFocusChange, EnableMouseCapture,
        Event, KeyEventKind,
    },
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use data::{Data, Locale};
use input::{ActiveInputDevice, gamepad::GamepadManager};
use ratatui::{Terminal, backend::CrosstermBackend};
use renderer::sprite_loader::Sprites;
use std::{
    env,
    io::{self, Stdout, Write},
    path::PathBuf,
    time::{Duration, Instant},
};
use storage::{Storage, default_save_dir};
use theme::ThemeId;

fn print_version() {
    println!(
        "Tetra Master TUI (tmt) {}\n\
         Copyright (C) 2026 Zaxaerith\n\
         License GPLv3: GNU GPL version 3 only <https://gnu.org/licenses/gpl-3.0.html>.\n\
         This is free software: you are free to change and redistribute it.\n\
         There is NO WARRANTY, to the extent permitted by law.",
        env!("CARGO_PKG_VERSION")
    );
}

fn print_help() {
    println!(
        "Tetra Master TUI (tmt) - Native Rust terminal FFIX Tetra Master game\n\n\
         USAGE:\n\
         \ttmt [OPTIONS]\n\n\
         OPTIONS:\n\
         \t--lang <CODE>        Override startup language (zh-CN | zh-TW | en | ja)\n\
         \t--theme <NAME>       Override theme ({})\n\
         \t--engine-p2 <CMD>    Mount external TMI v1 stdio engine as Red Opponent (e.g. \"tmt-engine\")\n\
         \t--assets-dir <DIR>   Load/hot-reload external assets & .px v3 sprites\n\
         \t--save-dir <DIR>     Override local save/settings directory\n\
         \t--original-art-only  Load only original-tmt pixel art (skip fan-adapted sprites)\n\
         \t--preview            Launch the standalone 112-asset Pixel Gallery (.px v3)\n\
         \t-V, --version        Show version and GNU GPLv3 license notice\n\
         \t-h, --help           Show this help message",
        ThemeId::cli_help_list()
    );
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct CliOptions {
    pub lang: Option<Locale>,
    pub theme: Option<ThemeId>,
    pub engine_p2: Option<String>,
    pub assets_dir: Option<PathBuf>,
    pub save_dir: Option<PathBuf>,
    pub start_preview: bool,
    pub original_art_only: bool,
    pub show_version: bool,
    pub show_help: bool,
}

pub(crate) fn parse_cli_args<I, S>(args: I) -> Result<CliOptions, String>
where
    I: IntoIterator<Item = S>,
    S: Into<String>,
{
    let mut opts = CliOptions::default();
    let mut iter = args.into_iter().map(Into::into);
    while let Some(arg) = iter.next() {
        if let Some(val) = arg.strip_prefix("--lang=") {
            let Some(loc) = Locale::from_cli(val) else {
                return Err(format!(
                    "Unsupported --lang value '{val}' (expected: zh-CN | zh-TW | en | ja)\nRun `tmt --help` for usage."
                ));
            };
            opts.lang = Some(loc);
            continue;
        }
        if let Some(val) = arg.strip_prefix("--theme=") {
            let Some(th) = ThemeId::from_code(val) else {
                return Err(format!(
                    "Unsupported --theme value '{val}' (expected: {})\nRun `tmt --help` for usage.",
                    ThemeId::cli_help_list()
                ));
            };
            opts.theme = Some(th);
            continue;
        }
        if let Some(val) = arg.strip_prefix("--engine-p2=") {
            let trimmed = val.trim();
            if trimmed.is_empty() {
                return Err("Missing command for --engine-p2\nRun `tmt --help` for usage.".into());
            }
            opts.engine_p2 = Some(trimmed.to_string());
            continue;
        }
        if let Some(val) = arg.strip_prefix("--assets-dir=") {
            if val.trim().is_empty() {
                return Err("Missing value for --assets-dir\nRun `tmt --help` for usage.".into());
            }
            opts.assets_dir = Some(PathBuf::from(val));
            continue;
        }
        if let Some(val) = arg.strip_prefix("--save-dir=") {
            if val.trim().is_empty() {
                return Err("Missing value for --save-dir\nRun `tmt --help` for usage.".into());
            }
            opts.save_dir = Some(PathBuf::from(val));
            continue;
        }

        match arg.as_str() {
            "--preview" => opts.start_preview = true,
            "--original-art-only" => opts.original_art_only = true,
            "--lang" => {
                let Some(val) = iter.next() else {
                    return Err(
                        "Missing value for --lang (expected: zh-CN | zh-TW | en | ja)\nRun `tmt --help` for usage."
                            .into(),
                    );
                };
                let Some(loc) = Locale::from_cli(&val) else {
                    return Err(format!(
                        "Unsupported --lang value '{val}' (expected: zh-CN | zh-TW | en | ja)\nRun `tmt --help` for usage."
                    ));
                };
                opts.lang = Some(loc);
            }
            "--theme" => {
                let Some(val) = iter.next() else {
                    return Err(format!(
                        "Missing value for --theme (expected: {})\nRun `tmt --help` for usage.",
                        ThemeId::cli_help_list()
                    ));
                };
                let Some(th) = ThemeId::from_code(&val) else {
                    return Err(format!(
                        "Unsupported --theme value '{val}' (expected: {})\nRun `tmt --help` for usage.",
                        ThemeId::cli_help_list()
                    ));
                };
                opts.theme = Some(th);
            }
            "--engine-p2" => {
                let Some(val) = iter.next() else {
                    return Err(
                        "Missing command for --engine-p2\nRun `tmt --help` for usage.".into(),
                    );
                };
                let trimmed = val.trim();
                if trimmed.is_empty() {
                    return Err(
                        "Missing command for --engine-p2\nRun `tmt --help` for usage.".into(),
                    );
                }
                opts.engine_p2 = Some(trimmed.to_string());
            }
            "--assets-dir" => {
                let Some(val) = iter.next() else {
                    return Err(
                        "Missing value for --assets-dir\nRun `tmt --help` for usage.".into(),
                    );
                };
                opts.assets_dir = Some(PathBuf::from(val));
            }
            "--save-dir" => {
                let Some(val) = iter.next() else {
                    return Err("Missing value for --save-dir\nRun `tmt --help` for usage.".into());
                };
                opts.save_dir = Some(PathBuf::from(val));
            }
            "-V" | "--version" => opts.show_version = true,
            "-h" | "--help" => opts.show_help = true,
            other => {
                return Err(format!(
                    "Unknown option: {other}\nRun `tmt --help` for usage."
                ));
            }
        }
    }
    Ok(opts)
}

fn setup_terminal() -> io::Result<Terminal<CrosstermBackend<Stdout>>> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(
        stdout,
        EnterAlternateScreen,
        EnableMouseCapture,
        EnableFocusChange
    )?;
    let backend = CrosstermBackend::new(stdout);
    Terminal::new(backend)
}

fn restore_terminal() {
    let _ = disable_raw_mode();
    let mut stdout = io::stdout();
    let _ = execute!(
        stdout,
        DisableFocusChange,
        DisableMouseCapture,
        LeaveAlternateScreen
    );
    let _ = stdout.flush();
}

fn install_panic_hook() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        restore_terminal();
        default_hook(info);
    }));
}

fn main() {
    let opts = match parse_cli_args(env::args().skip(1)) {
        Ok(o) => o,
        Err(msg) => {
            eprintln!("error: {msg}");
            std::process::exit(2);
        }
    };
    if opts.show_version {
        print_version();
        return;
    }
    if opts.show_help {
        print_help();
        return;
    }

    let data = match Data::load(opts.assets_dir.as_deref()) {
        Ok(d) => d,
        Err(err) => {
            eprintln!("error: failed to load game data: {err}");
            std::process::exit(1);
        }
    };
    let sprites = match Sprites::load(opts.assets_dir.as_deref(), opts.original_art_only) {
        Ok(s) => s,
        Err(err) => {
            eprintln!("error: failed to load sprites: {err}");
            std::process::exit(1);
        }
    };
    let storage = Storage::new(opts.save_dir.unwrap_or_else(default_save_dir));
    let (mut settings, _warn) = storage.load_settings();
    if let Some(lang) = opts.lang {
        settings.locale = lang;
    }
    if let Some(theme) = opts.theme {
        settings.theme = theme;
    }

    install_panic_hook();
    let mut terminal = match setup_terminal() {
        Ok(t) => t,
        Err(err) => {
            restore_terminal();
            eprintln!("error: failed to initialize terminal: {err}");
            std::process::exit(1);
        }
    };

    let mut app = App::new(
        data,
        sprites,
        storage,
        settings,
        opts.engine_p2,
        opts.start_preview,
    );
    let mut gamepad = GamepadManager::new();
    let mut terminal_focused = true;
    let tick_rate = Duration::from_millis(33);
    let mut last_tick = Instant::now();

    let run_result: io::Result<()> = (|| {
        while !app.should_quit {
            app.detected_pad_style = gamepad.detected_style;
            app.connected_gamepad = gamepad.connected_name.clone();
            terminal.draw(|frame| app.render(frame))?;

            let timeout = tick_rate.saturating_sub(last_tick.elapsed());
            if event::poll(timeout)? {
                match event::read()? {
                    Event::FocusLost => {
                        terminal_focused = false;
                        gamepad.on_focus_lost();
                    }
                    Event::FocusGained => {
                        terminal_focused = true;
                    }
                    Event::Key(key) if key.kind == KeyEventKind::Press => {
                        app.handle_key_event(key);
                    }
                    Event::Mouse(mouse) => {
                        app.handle_mouse(mouse);
                    }
                    Event::Resize(_, _) => {}
                    _ => {}
                }
            }

            let now = Instant::now();
            if now.duration_since(last_tick) >= tick_rate {
                let dt = now.duration_since(last_tick);
                last_tick = now;

                if terminal_focused {
                    let buttons = gamepad.poll_buttons(dt);
                    for tok in buttons {
                        app.active_device = ActiveInputDevice::Gamepad;
                        if let Some(action) = app.settings.controls.map_gamepad_button(tok) {
                            app.handle_action(action);
                        }
                    }
                } else {
                    gamepad.drain_while_unfocused();
                }

                app.tick(dt);
            }
        }
        Ok(())
    })();

    restore_terminal();
    if let Err(err) = run_result {
        eprintln!("error: runtime failure: {err}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_parses_all_wave_r1_flags() {
        let opts = parse_cli_args([
            "--lang",
            "ja",
            "--theme=treno",
            "--engine-p2",
            "tmt-engine",
            "--assets-dir",
            "custom_assets",
            "--save-dir=custom_save",
            "--original-art-only",
            "--preview",
        ])
        .unwrap();
        assert_eq!(opts.lang, Some(Locale::Ja));
        assert_eq!(opts.theme, Some(ThemeId::Treno));
        assert_eq!(opts.engine_p2.as_deref(), Some("tmt-engine"));
        assert_eq!(opts.assets_dir, Some(PathBuf::from("custom_assets")));
        assert_eq!(opts.save_dir, Some(PathBuf::from("custom_save")));
        assert!(opts.original_art_only);
        assert!(opts.start_preview);
    }
}
