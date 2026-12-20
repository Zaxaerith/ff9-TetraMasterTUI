// SPDX-License-Identifier: GPL-3.0-only

//! TMI v1 uses newline-delimited UTF-8 and zero-based action tokens:
//! `p:<hand_slot>:<pos>` and `b:<defender_pos>`.

use std::io::{self, BufRead, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, ScopedJoinHandle};

use tmt_core::{
    BOARD_SIZE, BotView, CARD_COUNT, HAND_SIZE, MAX_BLOCKED, MatchPhase, MoveAction, Owner, TMPos,
    VisibleCell,
};

use crate::belief::stat_support;
use crate::search::choose;
use crate::{AiDifficulty, SearchConfig, evaluate_position};

pub const VERSION: u8 = 1;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GoOptions {
    pub movetime: Option<u64>,
    pub depth: Option<u8>,
    pub seed: Option<u64>,
}

impl GoOptions {
    fn apply(self, mut cfg: SearchConfig) -> SearchConfig {
        if let Some(value) = self.movetime {
            cfg.time_budget_ms = value;
        }
        if let Some(value) = self.depth {
            cfg.max_depth = value;
        }
        if let Some(value) = self.seed {
            cfg.seed = value;
        }
        cfg
    }
}

#[derive(Debug)]
pub enum Command {
    Tmi,
    IsReady,
    NewGame,
    SetOption { name: String, value: String },
    Position(Box<BotView>),
    Legal,
    Go(GoOptions),
    Eval,
    Stop,
    Quit,
}

pub fn format_action(action: MoveAction) -> String {
    match action {
        MoveAction::PlaceCard { hand_slot, pos } => format!("p:{hand_slot}:{pos}"),
        MoveAction::SelectBattleTarget { defender_pos } => format!("b:{defender_pos}"),
    }
}

fn number<T: std::str::FromStr>(value: &str) -> Result<T, String> {
    value.parse().map_err(|_| format!("invalid number {value}"))
}

fn index(value: &str, upper: usize) -> Result<u8, String> {
    let value: u8 = number(value)?;
    if usize::from(value) >= upper {
        return Err(format!("index {value} outside 0..{upper}"));
    }
    Ok(value)
}

pub fn parse_action(input: &str) -> Result<MoveAction, String> {
    let parts: Vec<_> = input.split(':').collect();
    match parts.as_slice() {
        ["p", slot, pos] => Ok(MoveAction::PlaceCard {
            hand_slot: index(slot, HAND_SIZE)?,
            pos: index(pos, BOARD_SIZE)?,
        }),
        ["b", pos] => Ok(MoveAction::SelectBattleTarget {
            defender_pos: index(pos, BOARD_SIZE)?,
        }),
        _ => Err("invalid action token".into()),
    }
}

fn parse_go(args: &str) -> Result<GoOptions, String> {
    let mut options = GoOptions::default();
    let mut words = args.split_whitespace();
    while let Some(key) = words.next() {
        if key == "infinite" {
            options.movetime = Some(0);
            continue;
        }
        let value = words.next().ok_or_else(|| format!("missing {key} value"))?;
        match key {
            "movetime" => options.movetime = Some(number(value)?),
            "depth" => options.depth = Some(depth(value)?),
            "seed" => options.seed = Some(number(value)?),
            _ => return Err(format!("unknown go option {key}")),
        }
    }
    Ok(options)
}

fn depth(value: &str) -> Result<u8, String> {
    let value: u8 = number(value)?;
    if !(1..=10).contains(&value) {
        return Err("depth must be in 1..=10".into());
    }
    Ok(value)
}

fn parse_option(args: &str) -> Result<Command, String> {
    let words: Vec<_> = args.split_whitespace().collect();
    let Some(separator) = words.iter().position(|&word| word == "value") else {
        return Err("expected setoption name <name> value <value>".into());
    };
    if words.first() != Some(&"name") || separator < 2 || separator + 1 == words.len() {
        return Err("expected setoption name <name> value <value>".into());
    }
    Ok(Command::SetOption {
        name: words[1..separator].join(" "),
        value: words[separator + 1..].join(" "),
    })
}

fn set_option(cfg: &mut SearchConfig, name: &str, value: &str) -> Result<(), String> {
    let normalized = name.to_ascii_lowercase().replace([' ', '_', '-'], "");
    match normalized.as_str() {
        "difficulty" => {
            cfg.difficulty = match value.to_ascii_lowercase().as_str() {
                "novice" => AiDifficulty::Novice,
                "adept" => AiDifficulty::Adept,
                "veteran" => AiDifficulty::Veteran,
                "master" => AiDifficulty::Master,
                _ => return Err(format!("unknown difficulty {value}")),
            };
        }
        "timebudget" | "timebudgetms" | "movetime" => cfg.time_budget_ms = number(value)?,
        "depth" | "maxdepth" => cfg.max_depth = depth(value)?,
        "seed" => cfg.seed = number(value)?,
        _ => return Err(format!("unknown option {name}")),
    }
    Ok(())
}

fn split_head(line: &str) -> (&str, &str) {
    let line = line.trim();
    match line.split_once(char::is_whitespace) {
        Some((head, tail)) => (head, tail.trim()),
        None => (line, ""),
    }
}

pub fn parse_command(line: &str) -> Result<Command, String> {
    let (verb, args) = split_head(line);
    match (verb, args) {
        ("tmi", "") => Ok(Command::Tmi),
        ("isready", "") => Ok(Command::IsReady),
        ("tmi_newgame", "") => Ok(Command::NewGame),
        ("setoption", args) => parse_option(args),
        ("position", args) => {
            let (format, payload) = split_head(args);
            if format != "tmpos" {
                return Err("expected position tmpos <v1:position>".into());
            }
            let position = TMPos::parse(payload).map_err(|error| error.to_string())?;
            let view = match position {
                TMPos::Masked(view) => view,
                TMPos::Full(state) => Box::new(state.bot_view(state.turn())),
            };
            validate_view(&view)?;
            Ok(Command::Position(view))
        }
        ("legal", "") => Ok(Command::Legal),
        ("go", args) => Ok(Command::Go(parse_go(args)?)),
        ("eval", "") => Ok(Command::Eval),
        ("stop", "") => Ok(Command::Stop),
        ("quit", "") => Ok(Command::Quit),
        _ => Err(format!("unknown or malformed command {verb}")),
    }
}

/// The core validates full TMPos itself. Masked TMPos comes from external
/// clients, so check the public position invariants before sampling it.
fn validate_view(view: &BotView) -> Result<(), String> {
    let mut slots = [[false; HAND_SIZE]; 2];
    let mut placed = [0usize; 2];
    let mut blocked = 0;
    for (slot, card) in view.my_hand.iter().enumerate() {
        if let Some(card) = card {
            if usize::from(card.species_id) >= CARD_COUNT {
                return Err("invalid hand species".into());
            }
            slots[view.side.index()][slot] = true;
        }
    }
    for cell in view.board {
        match cell {
            VisibleCell::Blocked => blocked += 1,
            VisibleCell::Occupied(unit) => {
                let card = unit.card;
                let slot = slots[unit.origin.owner.index()]
                    .get_mut(unit.origin.hand_slot as usize)
                    .ok_or("invalid origin hand slot")?;
                if *slot
                    || usize::from(card.species_id) >= CARD_COUNT
                    || [card.atk, card.pdef, card.mdef]
                        .iter()
                        .any(|stat| stat.high_nibble > 15)
                    || stat_support(card).is_empty()
                {
                    return Err("invalid visible card".into());
                }
                *slot = true;
                placed[unit.origin.owner.index()] += 1;
            }
            VisibleCell::Empty => {}
        }
    }
    if !slots[view.side.index()].iter().all(|&used| used)
        || placed[view.side.flip().index()] + usize::from(view.opp_hand_count) != HAND_SIZE
        || placed[0] + placed[1] != usize::from(view.move_index)
        || placed[0].abs_diff(placed[1]) > 1
        || blocked > MAX_BLOCKED
    {
        return Err("invalid position counts".into());
    }
    match &view.phase {
        MatchPhase::PlaceCard
            if view.move_index < 10
                && placed[view.turn.index()] <= placed[view.turn.flip().index()] =>
        {
            Ok(())
        }
        MatchPhase::Finished(_) if view.move_index == 10 => Ok(()),
        MatchPhase::SelectBattleTarget {
            attacker_pos,
            pending_targets,
        } if view.turn == Owner::Player
            && placed[view.turn.index()] >= placed[view.turn.flip().index()] =>
        {
            let Some(VisibleCell::Occupied(attacker)) = view.board.get(*attacker_pos as usize)
            else {
                return Err("invalid attacker".into());
            };
            if attacker.owner != view.turn || attacker.origin.owner != view.turn {
                return Err("invalid attacker owner".into());
            }
            let targets: Vec<_> = attacker
                .card
                .arrows
                .directions()
                .filter_map(|dir| {
                    let pos = dir.neighbor(*attacker_pos)?;
                    let VisibleCell::Occupied(defender) = view.board[pos as usize] else {
                        return None;
                    };
                    (defender.owner != attacker.owner
                        && defender.card.arrows.contains(dir.opposite()))
                    .then_some(pos)
                })
                .collect();
            if targets.len() < 2 || targets != *pending_targets {
                return Err("invalid pending target list".into());
            }
            Ok(())
        }
        _ => Err("invalid match phase".into()),
    }
}

const INTRO: &str = concat!(
    "id name tmt-engine\n",
    "id version 1\n",
    "option name Difficulty type combo default Adept var Novice var Adept var Veteran var Master\n",
    "option name TimeBudgetMs type spin default 250 min 0 max 18446744073709551615\n",
    "option name MaxDepth type spin default 4 min 1 max 10\n",
    "option name Seed type string default 0\n",
    "tmiok"
);

struct Job<'scope> {
    stop: Arc<AtomicBool>,
    handle: ScopedJoinHandle<'scope, io::Result<()>>,
}

fn finish(job: &mut Option<Job<'_>>) -> io::Result<()> {
    if let Some(job) = job.take() {
        job.stop.store(true, Ordering::Relaxed);
        job.handle.join().expect("search worker panicked")?;
    }
    Ok(())
}

fn respond<W: Write>(output: &Mutex<W>, message: &str) -> io::Result<()> {
    let mut output = output.lock().expect("TMI output lock");
    writeln!(output, "{message}")?;
    output.flush()
}

fn error<W: Write>(output: &Mutex<W>, message: &str) -> io::Result<()> {
    respond(output, &format!("info string error {message}"))
}

/// Serve a TMI session. Search runs independently of the reader so `stop`
/// and `isready` remain available during a depth-limited search.
pub fn serve<R: BufRead, W: Write + Send>(reader: R, writer: W) -> io::Result<()> {
    let output = Mutex::new(writer);
    thread::scope(|scope| {
        let mut cfg = SearchConfig::default();
        let mut view: Option<BotView> = None;
        let mut job = None;
        let session = (|| {
            for line in reader.lines() {
                let line = line?;
                if line.trim().is_empty() {
                    continue;
                }
                let command = match parse_command(&line) {
                    Ok(command) => command,
                    Err(message) => {
                        error(&output, &message)?;
                        continue;
                    }
                };
                match command {
                    Command::Tmi => respond(&output, INTRO)?,
                    Command::IsReady => respond(&output, "readyok")?,
                    Command::NewGame => {
                        finish(&mut job)?;
                        view = None;
                    }
                    Command::SetOption { name, value } => {
                        if let Err(message) = set_option(&mut cfg, &name, &value) {
                            error(&output, &message)?;
                        }
                    }
                    Command::Position(position) => {
                        finish(&mut job)?;
                        view = Some(*position);
                    }
                    Command::Legal => {
                        if let Some(view) = &view {
                            let actions = view.legal_moves();
                            let tokens: Vec<_> = actions.into_iter().map(format_action).collect();
                            let response = format!("legal {}", tokens.join(" "));
                            respond(&output, response.trim_end())?;
                        } else {
                            error(&output, "position required")?;
                        }
                    }
                    Command::Eval => {
                        if let Some(view) = &view {
                            respond(&output, &format!("eval cp {}", evaluate_position(view)))?;
                        } else {
                            error(&output, "position required")?;
                        }
                    }
                    Command::Go(options) => {
                        finish(&mut job)?;
                        let Some(view) = view.clone() else {
                            error(&output, "position required")?;
                            continue;
                        };
                        if view.legal_moves().is_empty() {
                            respond(&output, "bestmove none")?;
                            continue;
                        }
                        let search = options.apply(cfg);
                        let stop = Arc::new(AtomicBool::new(false));
                        let cancelled = Arc::clone(&stop);
                        let output = &output;
                        let handle = scope.spawn(move || {
                        let result = choose(&view, search, Some(&cancelled));
                        let pv: Vec<_> = result.pv.into_iter().map(format_action).collect();
                        respond(
                            output,
                            &format!(
                                "info depth {} score cp {} winprob {:.6} nodes {} pv {}\nbestmove {}",
                                result.depth,
                                result.eval_cp,
                                result.expected_win_prob,
                                result.nodes,
                                pv.join(" "),
                                format_action(result.best_action)
                            ),
                        )
                    });
                        job = Some(Job { stop, handle });
                    }
                    Command::Stop => finish(&mut job)?,
                    Command::Quit => break,
                }
            }
            Ok(())
        })();
        let stopped = finish(&mut job);
        session.and(stopped)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::selection_game;

    #[test]
    fn parses_command_and_action_syntax() {
        assert!(matches!(parse_command(" tmi "), Ok(Command::Tmi)));
        assert!(matches!(
            parse_command("go movetime 12 depth 3 seed 9"),
            Ok(Command::Go(GoOptions {
                movetime: Some(12),
                depth: Some(3),
                seed: Some(9)
            }))
        ));
        assert!(parse_command("go depth 0").is_err());
        assert!(parse_command("go movetime").is_err());
        assert!(parse_command("position tmpos v2:{}").is_err());
        assert!(parse_command("setoption name Seed").is_err());
        let action = MoveAction::PlaceCard {
            hand_slot: 4,
            pos: 15,
        };
        assert_eq!(parse_action(&format_action(action)).unwrap(), action);
        assert_eq!(
            parse_action("b:3").unwrap(),
            MoveAction::SelectBattleTarget { defender_pos: 3 }
        );
        assert!(parse_action("p:5:0").is_err());
        assert!(parse_action("b:16").is_err());
    }

    #[test]
    fn session_handles_masked_position_and_stop() {
        let (mut state, actions) = selection_game();
        for action in actions {
            state.apply_action(action).unwrap();
        }
        let view = state.bot_view(state.turn());
        let position = view.to_tmpos();
        let input = format!(
            "tmi\nisready\nposition tmpos {position}\nlegal\nsetoption name Difficulty value Master\ngo infinite\nstop\nquit\n"
        );
        let mut output = Vec::new();
        serve(io::Cursor::new(input), &mut output).unwrap();
        let output = String::from_utf8(output).unwrap();
        assert!(output.contains("tmiok\n"));
        assert!(output.contains("readyok\n"));
        assert!(output.contains("legal b:1 b:2\n"));
        let token = output
            .lines()
            .find_map(|line| line.strip_prefix("bestmove "))
            .unwrap();
        assert!(view.legal_moves().contains(&parse_action(token).unwrap()));
        assert_eq!(output.matches("bestmove ").count(), 1);
        assert!(!output.contains("info string error"));
    }
}
