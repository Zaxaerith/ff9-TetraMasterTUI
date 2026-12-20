// SPDX-License-Identifier: GPL-3.0-only
//! Pure-stdlib stdio `TMI v1` external engine client (`TmiClient`) + non-blocking
//! background AI thread worker (`AiMoveJob`) supporting both built-in `tmt-ai` and
//! external `--engine-p2 <CMD>` child processes.
//!
//! Security & fairness invariants (Contract 2 & `docs/05`):
//! - External engines receive strictly information-isolated `position tmpos <v1:...>`
//!   projected from `MatchState::bot_view(side)`.
//! - Every `bestmove` is validated against `view.legal_moves()`.
//! - Stdout reading runs on a dedicated thread with `recv_timeout` so stalled binaries
//!   never freeze the 30fps TUI; failures gracefully fall back to built-in `tmt_ai::choose_action`.

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};
use tmt_ai::coach::classify;
use tmt_ai::tmi::parse_action;
use tmt_ai::{
    AiDifficulty, CoachMoveFeedback, MultiPvLine, SearchConfig, choose_action,
    multi_pv_with_catalog,
};
use tmt_core::{
    BotView, CardCatalog, MoveAction, PuzzleDef, PuzzleVerification, ReplayAction, ReplayRecord,
    verify_puzzle_solvable_with_budget,
};

const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(3);
const MOVE_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_LINES_PER_STEP: usize = 512;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TmiClientError {
    InvalidCommand(String),
    SpawnFailed(String),
    IoError(String),
    Timeout(&'static str),
    ProtocolError(String),
    IllegalMove(String),
}

impl std::fmt::Display for TmiClientError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidCommand(m) => write!(f, "invalid engine command: {m}"),
            Self::SpawnFailed(m) => write!(f, "spawn failed: {m}"),
            Self::IoError(m) => write!(f, "stdio error: {m}"),
            Self::Timeout(stage) => write!(f, "timed out waiting for {stage}"),
            Self::ProtocolError(m) => write!(f, "TMI protocol error: {m}"),
            Self::IllegalMove(m) => write!(f, "illegal move from engine: {m}"),
        }
    }
}

/// Split a shell-like `--engine-p2` command string into `(program, args)`.
pub fn parse_command_line(raw: &str) -> Result<(String, Vec<String>), TmiClientError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(TmiClientError::InvalidCommand(
            "empty --engine-p2 command".into(),
        ));
    }

    let mut tokens = Vec::new();
    let mut cur = String::new();
    let mut in_token = false;
    let mut quote: Option<char> = None;
    let mut chars = trimmed.chars().peekable();

    while let Some(ch) = chars.next() {
        match quote {
            Some(q) => {
                if ch == q {
                    quote = None;
                } else if ch == '\\' && q == '"' && matches!(chars.peek(), Some('"') | Some('\\')) {
                    if let Some(escaped) = chars.next() {
                        cur.push(escaped);
                    }
                } else {
                    cur.push(ch);
                }
            }
            None => match ch {
                '\'' | '"' => {
                    quote = Some(ch);
                    in_token = true;
                }
                c if c.is_whitespace() => {
                    if in_token {
                        tokens.push(std::mem::take(&mut cur));
                        in_token = false;
                    }
                }
                c => {
                    cur.push(c);
                    in_token = true;
                }
            },
        }
    }

    if quote.is_some() {
        return Err(TmiClientError::InvalidCommand(
            "unterminated quote in --engine-p2 command".into(),
        ));
    }
    if in_token {
        tokens.push(cur);
    }
    if tokens.is_empty() {
        return Err(TmiClientError::InvalidCommand(
            "empty --engine-p2 command".into(),
        ));
    }

    let program = tokens.remove(0);
    Ok((program, tokens))
}

/// Active child-process `TMI v1` engine client.
pub struct TmiClient {
    child: Child,
    stdin: ChildStdin,
    rx: Receiver<Option<String>>,
    pub engine_name: String,
}

impl TmiClient {
    pub fn spawn(command_line: &str) -> Result<Self, TmiClientError> {
        let (program, args) = parse_command_line(command_line)?;
        let mut child = Command::new(&program)
            .args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| TmiClientError::SpawnFailed(format!("{program}: {e}")))?;

        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| TmiClientError::IoError("child stdin unavailable".into()))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| TmiClientError::IoError("child stdout unavailable".into()))?;

        let (tx, rx) = mpsc::channel::<Option<String>>();
        thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            let mut line = String::new();
            loop {
                line.clear();
                match reader.read_line(&mut line) {
                    Ok(0) => {
                        let _ = tx.send(None);
                        break;
                    }
                    Ok(_) => {
                        let trimmed = line.trim_end_matches(['\r', '\n']).to_string();
                        if tx.send(Some(trimmed)).is_err() {
                            break;
                        }
                    }
                    Err(_) => {
                        let _ = tx.send(None);
                        break;
                    }
                }
            }
        });

        let mut client = Self {
            child,
            stdin,
            rx,
            engine_name: program,
        };
        client.handshake()?;
        Ok(client)
    }

    fn send_line(&mut self, line: &str) -> Result<(), TmiClientError> {
        writeln!(self.stdin, "{line}")
            .and_then(|_| self.stdin.flush())
            .map_err(|e| TmiClientError::IoError(e.to_string()))
    }

    fn wait_for_line<F>(
        &mut self,
        timeout: Duration,
        stage: &'static str,
        mut on_line: F,
    ) -> Result<(), TmiClientError>
    where
        F: FnMut(&str) -> Result<bool, TmiClientError>,
    {
        let deadline = Instant::now() + timeout;
        for _ in 0..MAX_LINES_PER_STEP {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(TmiClientError::Timeout(stage));
            }
            match self.rx.recv_timeout(remaining) {
                Ok(Some(line)) => {
                    if on_line(line.trim())? {
                        return Ok(());
                    }
                }
                Ok(None) => {
                    return Err(TmiClientError::IoError(format!(
                        "engine closed stdout during {stage}"
                    )));
                }
                Err(RecvTimeoutError::Timeout) => return Err(TmiClientError::Timeout(stage)),
                Err(RecvTimeoutError::Disconnected) => {
                    return Err(TmiClientError::IoError(format!(
                        "reader thread disconnected during {stage}"
                    )));
                }
            }
        }
        Err(TmiClientError::ProtocolError(format!(
            "exceeded {MAX_LINES_PER_STEP} lines during {stage}"
        )))
    }

    fn handshake(&mut self) -> Result<(), TmiClientError> {
        self.send_line("tmi")?;
        let mut detected_name = None;
        self.wait_for_line(HANDSHAKE_TIMEOUT, "tmiok", |line| {
            if let Some(name) = line.strip_prefix("id name ") {
                let n = name.trim();
                if !n.is_empty() {
                    detected_name = Some(n.to_owned());
                }
            }
            Ok(line == "tmiok")
        })?;
        if let Some(name) = detected_name {
            self.engine_name = name;
        }
        self.send_line("isready")?;
        self.wait_for_line(HANDSHAKE_TIMEOUT, "readyok", |line| Ok(line == "readyok"))?;
        Ok(())
    }

    pub fn new_game(&mut self) -> Result<(), TmiClientError> {
        self.send_line("tmi_newgame")?;
        self.send_line("isready")?;
        self.wait_for_line(HANDSHAKE_TIMEOUT, "readyok", |line| Ok(line == "readyok"))
    }

    pub fn choose_move(
        &mut self,
        view: &BotView,
        movetime_ms: u64,
    ) -> Result<MoveAction, TmiClientError> {
        let pos_line = format!("position tmpos {}", view.to_tmpos());
        self.send_line(&pos_line)?;
        let go_line = if movetime_ms > 0 {
            format!("go movetime {movetime_ms}")
        } else {
            "go depth 4".into()
        };
        self.send_line(&go_line)?;

        let mut best: Option<MoveAction> = None;
        let timeout = MOVE_TIMEOUT.max(Duration::from_millis(movetime_ms.saturating_add(2500)));
        self.wait_for_line(timeout, "bestmove", |line| {
            if let Some(rest) = line.strip_prefix("bestmove ") {
                let token = rest.split_whitespace().next().unwrap_or("");
                let action = parse_action(token).map_err(TmiClientError::ProtocolError)?;
                best = Some(action);
                return Ok(true);
            }
            Ok(false)
        })?;

        let action =
            best.ok_or_else(|| TmiClientError::ProtocolError("missing bestmove".into()))?;
        if !view.legal_moves().contains(&action) {
            return Err(TmiClientError::IllegalMove(format!("{action:?}")));
        }
        Ok(action)
    }

    pub fn shutdown(&mut self) {
        let _ = self.send_line("stop");
        let _ = self.send_line("quit");
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for TmiClient {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Completed result from a non-blocking background AI / TMI move job.
#[derive(Debug, Clone)]
pub struct AiMoveOutcome {
    pub action: MoveAction,
    pub source_label: String,
    pub warning: Option<String>,
}

/// Non-blocking background AI worker polled from the 30fps main loop.
pub struct AiMoveJob {
    rx: Receiver<AiMoveOutcome>,
    started: Instant,
}

impl AiMoveJob {
    /// Launch a background built-in `tmt-ai` search on `BotView`.
    pub fn spawn_builtin(view: BotView, difficulty: AiDifficulty, seed: u64) -> Self {
        let (tx, rx) = mpsc::channel();
        let cfg = search_config_for(difficulty, seed);
        thread::spawn(move || {
            let result = choose_action(&view, cfg);
            let _ = tx.send(AiMoveOutcome {
                action: result.best_action,
                source_label: format!("AI ({difficulty:?})"),
                warning: None,
            });
        });
        Self {
            rx,
            started: Instant::now(),
        }
    }

    /// Launch a background external `TMI v1` engine query with automatic built-in fallback.
    pub fn spawn_external(command_line: String, view: BotView, seed: u64) -> Self {
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let outcome = match TmiClient::spawn(&command_line) {
                Ok(mut client) => {
                    let _ = client.new_game();
                    let name = client.engine_name.clone();
                    match client.choose_move(&view, 400) {
                        Ok(action) => AiMoveOutcome {
                            action,
                            source_label: format!("TMI ({name})"),
                            warning: None,
                        },
                        Err(err) => {
                            let fallback =
                                choose_action(&view, search_config_for(AiDifficulty::Adept, seed));
                            AiMoveOutcome {
                                action: fallback.best_action,
                                source_label: "AI (Fallback)".into(),
                                warning: Some(format!("TMI fallback: {err}")),
                            }
                        }
                    }
                }
                Err(err) => {
                    let fallback =
                        choose_action(&view, search_config_for(AiDifficulty::Adept, seed));
                    AiMoveOutcome {
                        action: fallback.best_action,
                        source_label: "AI (Fallback)".into(),
                        warning: Some(format!("TMI spawn failed: {err}")),
                    }
                }
            };
            let _ = tx.send(outcome);
        });
        Self {
            rx,
            started: Instant::now(),
        }
    }

    /// Non-blocking poll for completion.
    pub fn try_poll(&self) -> Option<AiMoveOutcome> {
        match self.rx.try_recv() {
            Ok(outcome) => Some(outcome),
            Err(TryRecvError::Empty) | Err(TryRecvError::Disconnected) => None,
        }
    }

    pub fn elapsed_ms(&self) -> u64 {
        self.started.elapsed().as_millis() as u64
    }
}

pub fn search_config_for(difficulty: AiDifficulty, seed: u64) -> SearchConfig {
    match difficulty {
        AiDifficulty::Novice => SearchConfig {
            difficulty,
            time_budget_ms: 100,
            max_depth: 2,
            seed,
        },
        AiDifficulty::Adept => SearchConfig {
            difficulty,
            time_budget_ms: 200,
            max_depth: 3,
            seed,
        },
        AiDifficulty::Veteran => SearchConfig {
            difficulty,
            time_budget_ms: 350,
            max_depth: 4,
            seed,
        },
        AiDifficulty::Master => SearchConfig {
            difficulty,
            time_budget_ms: 550,
            max_depth: 6,
            seed,
        },
    }
}

/// Rich per-ply Coach & Multi-PV analysis item (never debug-dumped; formatted cleanly in UI).
#[derive(Debug, Clone)]
pub struct CoachPlyAnalysis {
    pub step_idx: usize,
    pub feedback: CoachMoveFeedback,
    pub played_win_prob: f32,
    pub multi_pv: Vec<MultiPvLine>,
}

#[derive(Debug, Clone)]
pub enum CoachScanUpdate {
    Ply(Box<CoachPlyAnalysis>),
    Done,
}

/// Non-blocking background Multi-PV Coach replay scanner streaming ply-by-ply updates.
pub struct CoachScanJob {
    rx: Receiver<CoachScanUpdate>,
    pub total_moves: usize,
    pub completed: usize,
    pub finished: bool,
}

impl CoachScanJob {
    pub fn spawn(record: ReplayRecord, catalog: CardCatalog) -> Self {
        let total_moves = record
            .steps
            .iter()
            .filter(|s| matches!(s.action, ReplayAction::Move(_)))
            .count();
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let Ok(mut state) = record.initial_state() else {
                let _ = tx.send(CoachScanUpdate::Done);
                return;
            };
            let mut ply = 0usize;
            for (step_idx, step) in record.steps.iter().enumerate() {
                match step.action {
                    ReplayAction::Rematch => {
                        if state.rematch().is_err() {
                            break;
                        }
                    }
                    ReplayAction::Move(played_action) => {
                        let mover = state.turn();
                        let view = state.bot_view(mover);
                        let cfg = SearchConfig {
                            difficulty: AiDifficulty::Veteran,
                            time_budget_ms: 140,
                            max_depth: 3,
                            seed: u64::from(record.setup.seed).wrapping_add(step_idx as u64),
                        };
                        let legal_len = view.legal_moves().len().max(1);
                        let report =
                            multi_pv_with_catalog(&view, cfg, Some(&catalog), legal_len.min(64));
                        if let Some(best) = report.lines.first() {
                            let played_line = report
                                .lines
                                .iter()
                                .find(|line| line.action == played_action);
                            let (played_cp, played_win_prob) = match played_line {
                                Some(l) => (l.eval_cp, l.expected_win_prob),
                                None => (best.eval_cp, best.expected_win_prob),
                            };
                            let delta_cp = (best.eval_cp - played_cp).max(0);
                            let feedback = CoachMoveFeedback {
                                ply,
                                played_action,
                                best_action: best.action,
                                played_cp,
                                best_cp: best.eval_cp,
                                delta_cp,
                                tag: classify(delta_cp),
                            };
                            let analysis = CoachPlyAnalysis {
                                step_idx,
                                feedback,
                                played_win_prob,
                                multi_pv: report.lines.into_iter().take(4).collect(),
                            };
                            if tx.send(CoachScanUpdate::Ply(Box::new(analysis))).is_err() {
                                return;
                            }
                        }
                        if state.apply_action(played_action).is_err() {
                            break;
                        }
                        ply += 1;
                    }
                }
            }
            let _ = tx.send(CoachScanUpdate::Done);
        });
        Self {
            rx,
            total_moves,
            completed: 0,
            finished: false,
        }
    }

    pub fn drain_updates(&mut self) -> Vec<CoachPlyAnalysis> {
        let mut out = Vec::new();
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                CoachScanUpdate::Ply(item) => {
                    self.completed += 1;
                    out.push(*item);
                }
                CoachScanUpdate::Done => {
                    self.finished = true;
                    break;
                }
            }
        }
        out
    }
}

/// Non-blocking background exact solver for Workshop custom puzzles.
pub struct WorkshopVerifyJob {
    rx: Receiver<Result<PuzzleVerification, String>>,
    started: Instant,
}

impl WorkshopVerifyJob {
    pub fn spawn(puzzle: PuzzleDef, max_positions: usize) -> Self {
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let res = verify_puzzle_solvable_with_budget(&puzzle, max_positions)
                .map_err(|e| e.to_string());
            let _ = tx.send(res);
        });
        Self {
            rx,
            started: Instant::now(),
        }
    }

    pub fn try_poll(&self) -> Option<Result<PuzzleVerification, String>> {
        match self.rx.try_recv() {
            Ok(res) => Some(res),
            Err(TryRecvError::Empty) | Err(TryRecvError::Disconnected) => None,
        }
    }

    pub fn elapsed_ms(&self) -> u64 {
        self.started.elapsed().as_millis() as u64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_windows_and_quoted_engine_commands() {
        let (prog, args) =
            parse_command_line(r#""C:\Program Files\tmt-engine.exe" --flag 'hello world'"#)
                .unwrap();
        assert_eq!(prog, r"C:\Program Files\tmt-engine.exe");
        assert_eq!(args, vec!["--flag", "hello world"]);
        assert!(parse_command_line("   ").is_err());
        assert!(parse_command_line("\"unterminated").is_err());
    }
}
