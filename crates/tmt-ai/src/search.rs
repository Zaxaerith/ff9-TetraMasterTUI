// SPDX-License-Identifier: GPL-3.0-only

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use tmt_core::{BotView, CardCatalog, MatchPhase, MoveAction, Owner, effective_stats};

use crate::belief::{Belief, lower_cvar, seeded_rng};
use crate::eval::{self, Value, battle_win_probability};
use crate::fast_board::{FastBoard, Phase};
use crate::tt::{Bound, Table, zobrist};
use crate::{AiDifficulty, MultiPvLine, MultiPvReport, SearchConfig, SearchResult};

/// Guaranteed hard score bounds enclosing every terminal and heuristic `eval::position`.
const V_MIN: f64 = -2000.0;
const V_MAX: f64 = 2000.0;
const EPS: f64 = 1e-7;
const PVS_WINDOW: f64 = 1e-3;
const MAX_PLY: usize = 32;

struct Profile {
    depth: u8,
    samples: usize,
    risk: f64,
    temperature: f64,
}

fn profile(difficulty: AiDifficulty) -> Profile {
    match difficulty {
        AiDifficulty::Novice => Profile {
            depth: 1,
            samples: 2,
            risk: 0.0,
            temperature: 70.0,
        },
        AiDifficulty::Adept => Profile {
            depth: 2,
            samples: 4,
            risk: 0.05,
            temperature: 18.0,
        },
        AiDifficulty::Veteran => Profile {
            depth: 4,
            samples: 8,
            risk: 0.15,
            temperature: 4.0,
        },
        AiDifficulty::Master => Profile {
            depth: 6,
            samples: 16,
            risk: 0.25,
            temperature: 0.0,
        },
    }
}

#[derive(Clone, Debug)]
pub(crate) struct RankedAction {
    pub action: MoveAction,
    pub score: f64,
    pub win: f64,
    pub pv: Vec<MoveAction>,
}

impl RankedAction {
    pub fn cp(&self) -> i32 {
        self.score.round() as i32
    }
}

pub(crate) struct Report {
    pub ranked: Vec<RankedAction>,
    pub nodes: u64,
    pub depth: u8,
}

#[derive(Debug)]
struct Interrupted;

struct Context<'a> {
    side: Owner,
    started: Instant,
    budget: Option<Duration>,
    cancel: Option<&'a AtomicBool>,
    nodes: u64,
    table: Table,
    killers: [[Option<MoveAction>; 2]; MAX_PLY],
}

impl<'a> Context<'a> {
    fn new(side: Owner, cfg: SearchConfig, cancel: Option<&'a AtomicBool>) -> Self {
        Self {
            side,
            started: Instant::now(),
            budget: (cfg.time_budget_ms != 0).then(|| Duration::from_millis(cfg.time_budget_ms)),
            cancel,
            nodes: 0,
            table: Table::new(),
            killers: [[None; 2]; MAX_PLY],
        }
    }

    #[inline]
    fn visit(&mut self) -> Result<(), Interrupted> {
        if self.cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
            return Err(Interrupted);
        }
        // Check wall-clock budget every 256 nodes to avoid per-node timer syscalls.
        if (self.nodes & 255) == 0
            && self
                .budget
                .is_some_and(|budget| self.started.elapsed() >= budget)
        {
            return Err(Interrupted);
        }
        self.nodes += 1;
        Ok(())
    }

    #[inline]
    fn record_killer(&mut self, ply: usize, action: MoveAction) {
        if ply < MAX_PLY && self.killers[ply][0] != Some(action) {
            self.killers[ply][1] = self.killers[ply][0];
            self.killers[ply][0] = Some(action);
        }
    }

    /// Tactical move ordering heuristic (zero heap allocation):
    /// 1. TT best move
    /// 2. Uncontested multi-flip arrow captures
    /// 3. High-win-probability Combo battle entries
    /// 4. Killer moves
    fn move_score(
        &self,
        board: &FastBoard,
        action: MoveAction,
        ply: usize,
        tt_move: Option<MoveAction>,
    ) -> i32 {
        if tt_move == Some(action) {
            return 1_000_000;
        }
        let tactical = match action {
            MoveAction::PlaceCard { hand_slot, pos } => {
                let Some(card) = board.hands[board.turn.index()][hand_slot as usize] else {
                    return i32::MIN / 2;
                };
                let mut simple = 0i32;
                let mut contested = 0i32;
                let mut best_battle = i32::MIN / 4;
                let own_combo = i32::from(board.combo_count(pos, card, board.turn));
                for dir in card.arrows.directions() {
                    if let Some(neighbor) = dir.neighbor(pos)
                        && let Some(defender) = board.cells[neighbor as usize].unit()
                        && defender.owner != board.turn
                    {
                        if defender.card.arrows.contains(dir.opposite()) {
                            contested += 1;
                            let (a, d) = effective_stats(card, defender.card);
                            let p = battle_win_probability(a, d);
                            let def_combo = i32::from(board.combo_count(
                                neighbor,
                                defender.card,
                                defender.owner,
                            ));
                            let gain = f64::from(1 + def_combo) * 200.0;
                            let loss = f64::from(1 + own_combo) * 200.0;
                            let swing = (p * gain - (1.0 - p) * loss).round() as i32;
                            if swing > best_battle {
                                best_battle = swing;
                            }
                        } else {
                            simple += 1;
                        }
                    }
                }
                if contested == 0 {
                    // Clean uncontested multi-flip captures are top tactical priority.
                    simple * 240 + (card.arrows.0.count_ones() as i32) * 4
                } else {
                    best_battle + simple * 40
                }
            }
            MoveAction::SelectBattleTarget { defender_pos } => {
                let Phase::Select(attacker) = board.phase else {
                    return 0;
                };
                let atk_card = board.unit(attacker).card;
                let def_unit = board.unit(defender_pos);
                let (a, d) = effective_stats(atk_card, def_unit.card);
                let p = battle_win_probability(a, d);
                let def_combo =
                    i32::from(board.combo_count(defender_pos, def_unit.card, def_unit.owner));
                (p * f64::from(1 + def_combo) * 250.0).round() as i32
            }
        };
        let killer_bonus = if ply < MAX_PLY {
            if self.killers[ply][0] == Some(action) {
                180
            } else if self.killers[ply][1] == Some(action) {
                120
            } else {
                0
            }
        } else {
            0
        };
        tactical + killer_bonus
    }

    /// Pick the single highest-priority move for Star2 probing without sorting all moves.
    fn pick_probe_move(&self, board: &FastBoard, ply: usize) -> Option<MoveAction> {
        let tt_move = self.table.probe(zobrist(board)).and_then(|e| e.best_action);
        let actions = board.legal_actions_stack();
        let slice = actions.as_slice();
        if slice.is_empty() {
            return None;
        }
        if let Some(mv) = tt_move
            && slice.contains(&mv)
        {
            return Some(mv);
        }
        let mut best_action = slice[0];
        let mut best_score = self.move_score(board, best_action, ply, None);
        for &action in &slice[1..] {
            let score = self.move_score(board, action, ply, None);
            if score > best_score {
                best_score = score;
                best_action = action;
            }
        }
        Some(best_action)
    }

    /// Expectimax with Alpha-Beta (PVS) on decision nodes and Star1/Star2
    /// probability bound pruning on battle chance nodes.
    fn alphabeta(
        &mut self,
        board: &FastBoard,
        depth: u8,
        ply: usize,
        mut alpha: f64,
        mut beta: f64,
    ) -> Result<Value, Interrupted> {
        self.visit()?;

        if board.phase == Phase::Finished || (board.phase == Phase::Place && depth == 0) {
            return Ok(eval::position(board, self.side));
        }

        let orig_alpha = alpha;
        let orig_beta = beta;
        let key = zobrist(board);
        let mut tt_move = None;
        if let Some(entry) = self.table.probe(key) {
            tt_move = entry.best_action;
            if entry.depth >= depth {
                match entry.bound {
                    Bound::Exact => return Ok(entry.value),
                    Bound::Lower => {
                        if entry.value.cp >= beta - EPS {
                            return Ok(entry.value);
                        }
                        if entry.value.cp > alpha {
                            alpha = entry.value.cp;
                        }
                    }
                    Bound::Upper => {
                        if entry.value.cp <= alpha + EPS {
                            return Ok(entry.value);
                        }
                        if entry.value.cp < beta {
                            beta = entry.value.cp;
                        }
                    }
                }
                if alpha >= beta - EPS {
                    return Ok(entry.value);
                }
            }
        }

        match board.phase {
            Phase::Battle { .. } => {
                self.chance_star(board, key, depth, ply, alpha, beta, orig_alpha, orig_beta)
            }
            Phase::Place | Phase::Select(_) => self.decision_pvs(
                board, key, depth, ply, alpha, beta, orig_alpha, orig_beta, tt_move,
            ),
            Phase::Finished => unreachable!("handled above"),
        }
    }

    /// Star2 probing + Star1 exact probability-window pruning on battle chance nodes.
    #[allow(clippy::too_many_arguments)]
    fn chance_star(
        &mut self,
        board: &FastBoard,
        key: u64,
        depth: u8,
        ply: usize,
        alpha: f64,
        beta: f64,
        orig_alpha: f64,
        orig_beta: f64,
    ) -> Result<Value, Interrupted> {
        let outcomes = board.battle_outcomes_stack();
        let n = outcomes.len();
        let mut lows = [V_MIN; 4];
        let mut highs = [V_MAX; 4];

        // Star2 probing phase: tighten child bounds on decision children using
        // a single move probe when searching with a non-trivial alpha-beta window.
        if depth >= 2 && (beta - alpha) < (V_MAX - V_MIN) - 1.0 {
            for i in 0..n {
                let (prob, ref child) = *outcomes.get(i);
                if prob < 0.05 || !matches!(child.phase, Phase::Place | Phase::Select(_)) {
                    continue;
                }
                let child_depth = depth.saturating_sub(u8::from(board.turn != child.turn));
                if child_depth == 0 {
                    continue;
                }
                let Some(probe_action) = self.pick_probe_move(child, ply + 1) else {
                    continue;
                };
                let after_probe = child.apply(probe_action);
                let probe_depth =
                    child_depth.saturating_sub(u8::from(child.turn != after_probe.turn));

                if child.turn == self.side {
                    // MAX child: any single move provides a valid lower bound.
                    let mut other_min = 0.0;
                    for (j, &lo) in lows.iter().enumerate().take(n) {
                        if j != i {
                            other_min += outcomes.get(j).0 * lo;
                        }
                    }
                    let need_beta = (beta - other_min) / prob;
                    if need_beta <= V_MAX {
                        let w_a = (need_beta - PVS_WINDOW).clamp(V_MIN, V_MAX - PVS_WINDOW);
                        let w_b = (need_beta + PVS_WINDOW).clamp(w_a + PVS_WINDOW, V_MAX);
                        let val = self.alphabeta(&after_probe, probe_depth, ply + 2, w_a, w_b)?;
                        // Exact or fail-high gives a valid lower bound on after_probe <= max(child).
                        if val.cp > w_a + EPS {
                            lows[i] = lows[i].max(val.cp.min(V_MAX));
                            let mut lower_sum = 0.0;
                            for (j, &lo) in lows.iter().enumerate().take(n) {
                                lower_sum += outcomes.get(j).0 * lo;
                            }
                            if lower_sum >= beta - EPS {
                                let res = Value {
                                    cp: lower_sum,
                                    win: val.win,
                                };
                                self.table.store(key, depth, Bound::Lower, res, None);
                                return Ok(res);
                            }
                        }
                    }
                } else {
                    // MIN child: any single move provides a valid upper bound.
                    let mut other_max = 0.0;
                    for (j, &hi) in highs.iter().enumerate().take(n) {
                        if j != i {
                            other_max += outcomes.get(j).0 * hi;
                        }
                    }
                    let need_alpha = (alpha - other_max) / prob;
                    if need_alpha >= V_MIN {
                        let w_b = (need_alpha + PVS_WINDOW).clamp(V_MIN + PVS_WINDOW, V_MAX);
                        let w_a = (need_alpha - PVS_WINDOW).clamp(V_MIN, w_b - PVS_WINDOW);
                        let val = self.alphabeta(&after_probe, probe_depth, ply + 2, w_a, w_b)?;
                        // Exact or fail-low gives a valid upper bound on after_probe >= min(child).
                        if val.cp < w_b - EPS {
                            highs[i] = highs[i].min(val.cp.max(V_MIN));
                            let mut upper_sum = 0.0;
                            for (j, &hi) in highs.iter().enumerate().take(n) {
                                upper_sum += outcomes.get(j).0 * hi;
                            }
                            if upper_sum <= alpha + EPS {
                                let res = Value {
                                    cp: upper_sum,
                                    win: val.win,
                                };
                                self.table.store(key, depth, Bound::Upper, res, None);
                                return Ok(res);
                            }
                        }
                    }
                }
            }
        }

        // Star1 exact weighted-expectation loop with dynamic child window narrowing.
        let mut sum_cp = 0.0;
        let mut sum_win = 0.0;
        for i in 0..n {
            let (prob, ref after) = *outcomes.get(i);
            let mut rem_max = 0.0;
            let mut rem_min = 0.0;
            for j in (i + 1)..n {
                let pj = outcomes.get(j).0;
                rem_max += pj * highs[j];
                rem_min += pj * lows[j];
            }

            let cur_upper = sum_cp + prob * highs[i] + rem_max;
            if cur_upper <= alpha + EPS {
                let res = Value {
                    cp: cur_upper,
                    win: sum_win,
                };
                self.table.store(key, depth, Bound::Upper, res, None);
                return Ok(res);
            }
            let cur_lower = sum_cp + prob * lows[i] + rem_min;
            if cur_lower >= beta - EPS {
                let res = Value {
                    cp: cur_lower,
                    win: sum_win,
                };
                self.table.store(key, depth, Bound::Lower, res, None);
                return Ok(res);
            }

            let child_alpha = (((alpha - sum_cp - rem_max) / prob).max(V_MIN) - EPS).max(V_MIN);
            let child_beta = (((beta - sum_cp - rem_min) / prob).min(V_MAX) + EPS).min(V_MAX);
            let (w_a, w_b) = if child_alpha < child_beta {
                (child_alpha, child_beta)
            } else {
                (V_MIN, V_MAX)
            };

            let child_depth = depth.saturating_sub(u8::from(board.turn != after.turn));
            let val = self.alphabeta(after, child_depth, ply + 1, w_a, w_b)?;

            if val.cp >= w_b - EPS && w_b < V_MAX - EPS {
                let lower_bound = sum_cp + prob * val.cp + rem_min;
                if lower_bound >= beta - EPS {
                    let res = Value {
                        cp: lower_bound,
                        win: sum_win + prob * val.win,
                    };
                    self.table.store(key, depth, Bound::Lower, res, None);
                    return Ok(res);
                }
            }
            if val.cp <= w_a + EPS && w_a > V_MIN + EPS {
                let upper_bound = sum_cp + prob * val.cp + rem_max;
                if upper_bound <= alpha + EPS {
                    let res = Value {
                        cp: upper_bound,
                        win: sum_win + prob * val.win,
                    };
                    self.table.store(key, depth, Bound::Upper, res, None);
                    return Ok(res);
                }
            }

            sum_cp += prob * val.cp;
            sum_win += prob * val.win;

            if i + 1 < n {
                if sum_cp + rem_min >= beta - EPS {
                    let res = Value {
                        cp: sum_cp + rem_min,
                        win: sum_win,
                    };
                    self.table.store(key, depth, Bound::Lower, res, None);
                    return Ok(res);
                }
                if sum_cp + rem_max <= alpha + EPS {
                    let res = Value {
                        cp: sum_cp + rem_max,
                        win: sum_win,
                    };
                    self.table.store(key, depth, Bound::Upper, res, None);
                    return Ok(res);
                }
            }
        }

        let res = Value {
            cp: sum_cp,
            win: sum_win,
        };
        let bound = if res.cp <= orig_alpha + EPS {
            Bound::Upper
        } else if res.cp >= orig_beta - EPS {
            Bound::Lower
        } else {
            Bound::Exact
        };
        self.table.store(key, depth, bound, res, None);
        Ok(res)
    }

    /// Alpha-Beta with Principal Variation Search (PVS) and on-demand move ordering.
    #[allow(clippy::too_many_arguments)]
    fn decision_pvs(
        &mut self,
        board: &FastBoard,
        key: u64,
        depth: u8,
        ply: usize,
        mut alpha: f64,
        mut beta: f64,
        orig_alpha: f64,
        orig_beta: f64,
        tt_move: Option<MoveAction>,
    ) -> Result<Value, Interrupted> {
        let maximizing = board.turn == self.side;
        let mut actions_buf = board.legal_actions_stack();
        let actions = actions_buf.as_mut_slice();
        let len = actions.len();
        debug_assert!(len > 0, "decision has a legal action");

        let mut scores = [0i32; 80];
        for i in 0..len {
            scores[i] = self.move_score(board, actions[i], ply, tt_move);
        }

        let mut best_val = Value {
            cp: if maximizing {
                f64::NEG_INFINITY
            } else {
                f64::INFINITY
            },
            win: 0.5,
        };
        let mut best_action = None;

        for idx in 0..len {
            // Selection-on-demand: bring the highest-scored remaining move to `idx`.
            let mut pick = idx;
            let mut pick_score = scores[idx];
            for (j, &sc) in scores.iter().enumerate().take(len).skip(idx + 1) {
                if sc > pick_score {
                    pick_score = sc;
                    pick = j;
                }
            }
            if pick != idx {
                actions.swap(idx, pick);
                scores.swap(idx, pick);
            }

            let action = actions[idx];
            let after = board.apply(action);
            let child_depth = depth.saturating_sub(u8::from(board.turn != after.turn));

            let val = if idx == 0 {
                self.alphabeta(&after, child_depth, ply + 1, alpha, beta)?
            } else if maximizing {
                let zw = (alpha + PVS_WINDOW).min(beta);
                let probe = self.alphabeta(&after, child_depth, ply + 1, alpha, zw)?;
                if probe.cp > alpha + EPS && probe.cp < beta - EPS {
                    self.alphabeta(&after, child_depth, ply + 1, alpha, beta)?
                } else {
                    probe
                }
            } else {
                let zw = (beta - PVS_WINDOW).max(alpha);
                let probe = self.alphabeta(&after, child_depth, ply + 1, zw, beta)?;
                if probe.cp < beta - EPS && probe.cp > alpha + EPS {
                    self.alphabeta(&after, child_depth, ply + 1, alpha, beta)?
                } else {
                    probe
                }
            };

            if maximizing {
                if val.cp > best_val.cp {
                    best_val = val;
                    best_action = Some(action);
                }
                if val.cp > alpha {
                    alpha = val.cp;
                }
                if alpha >= beta - EPS {
                    self.record_killer(ply, action);
                    break;
                }
            } else {
                if val.cp < best_val.cp {
                    best_val = val;
                    best_action = Some(action);
                }
                if val.cp < beta {
                    beta = val.cp;
                }
                if alpha >= beta - EPS {
                    self.record_killer(ply, action);
                    break;
                }
            }
        }

        let bound = if best_val.cp <= orig_alpha + EPS {
            Bound::Upper
        } else if best_val.cp >= orig_beta - EPS {
            Bound::Lower
        } else {
            Bound::Exact
        };
        self.table.store(key, depth, bound, best_val, best_action);
        Ok(best_val)
    }

    fn search_action(
        &mut self,
        board: &FastBoard,
        action: MoveAction,
        depth: u8,
    ) -> Result<Value, Interrupted> {
        let after = board.apply(action);
        let remaining = depth.saturating_sub(u8::from(board.turn != after.turn));
        self.alphabeta(&after, remaining, 1, V_MIN, V_MAX)
    }

    /// Fast, bounded root ordering, also available if a search is stopped
    /// before its first complete iteration.
    fn quick(&mut self, board: &FastBoard) -> (Value, Vec<MoveAction>) {
        self.nodes += 1;
        match board.phase {
            Phase::Battle { .. } => {
                let mut value = Value::default();
                for (p, after) in board.battle_outcomes_stack().iter() {
                    self.nodes += 1;
                    value.accumulate(*p, eval::position(after, self.side));
                }
                (value, Vec::new())
            }
            Phase::Select(_) => board
                .legal_actions_stack()
                .as_slice()
                .iter()
                .map(|&action| {
                    let (value, mut pv) = self.quick(&board.apply(action));
                    pv.insert(0, action);
                    (value, pv)
                })
                .max_by(|a, b| a.0.cp.total_cmp(&b.0.cp))
                .expect("pending targets"),
            _ => (eval::position(board, self.side), Vec::new()),
        }
    }
}

fn sorted(mut actions: Vec<RankedAction>) -> Vec<RankedAction> {
    actions.sort_by(|a, b| b.score.total_cmp(&a.score));
    actions
}

fn quick_rank(
    ctx: &mut Context<'_>,
    board: &FastBoard,
    actions: &[MoveAction],
) -> Vec<RankedAction> {
    sorted(
        actions
            .iter()
            .map(|&action| {
                let (value, mut pv) = ctx.quick(&board.apply(action));
                pv.insert(0, action);
                RankedAction {
                    action,
                    score: value.cp,
                    win: value.win,
                    pv,
                }
            })
            .collect(),
    )
}

fn rank_pass(
    ctx: &mut Context<'_>,
    boards: &[FastBoard],
    order: &[RankedAction],
    depth: u8,
    risk: f64,
) -> Result<Vec<RankedAction>, Interrupted> {
    let mut ranked = Vec::with_capacity(order.len());
    let mut values = Vec::with_capacity(boards.len());
    let mut samples = Vec::with_capacity(boards.len());
    for candidate in order {
        let action = candidate.action;
        values.clear();
        samples.clear();
        for board in boards {
            let value = ctx.search_action(board, action, depth)?;
            samples.push(value.cp);
            values.push(value);
        }
        let mean = samples.iter().sum::<f64>() / samples.len() as f64;
        let score = (1.0 - risk) * mean + risk * lower_cvar(&samples, 0.25);
        let win = values.iter().map(|v| v.win).sum::<f64>() / values.len() as f64;
        let rep_idx = values
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| (a.cp - mean).abs().total_cmp(&(b.cp - mean).abs()))
            .map(|(i, _)| i)
            .expect("sampled line");
        let pv = ctx.table.extract_pv(&boards[rep_idx], action, 16);
        ranked.push(RankedAction {
            action,
            score,
            win,
            pv,
        });
    }
    Ok(sorted(ranked))
}

pub(crate) fn analyze(view: &BotView, cfg: SearchConfig, cancel: Option<&AtomicBool>) -> Report {
    analyze_with_catalog(view, cfg, None, cancel)
}

pub(crate) fn analyze_with_catalog(
    view: &BotView,
    cfg: SearchConfig,
    catalog: Option<&CardCatalog>,
    cancel: Option<&AtomicBool>,
) -> Report {
    let actions = view.legal_moves();
    assert!(!actions.is_empty(), "search requires a legal action");
    let profile = profile(cfg.difficulty);
    let mut context = Context::new(view.side, cfg, cancel);
    let belief = Belief::with_catalog(view, catalog);
    let mut rng = seeded_rng(cfg.seed);
    let boards: Vec<_> = (0..profile.samples)
        .map(|_| belief.sample(&mut rng))
        .collect();

    let mut ranked = quick_rank(&mut context, &boards[0], &actions);
    let mut completed = 0;
    'iterations: {
        let Ok(first) = rank_pass(&mut context, &boards[..1], &ranked, 1, 0.0) else {
            break 'iterations;
        };
        ranked = first;
        completed = 1;
        // Complete progressively larger posterior batches before deepening.
        for count in [2, 4, 8, 16].into_iter().take_while(|&n| n <= boards.len()) {
            let Ok(next) = rank_pass(&mut context, &boards[..count], &ranked, 1, profile.risk)
            else {
                break 'iterations;
            };
            ranked = next;
        }
        for depth in 2..=cfg.max_depth.max(1).min(profile.depth) {
            match rank_pass(&mut context, &boards, &ranked, depth, profile.risk) {
                Ok(next) => {
                    ranked = next;
                    completed = depth;
                }
                Err(Interrupted) => break,
            }
        }
    }
    Report {
        ranked,
        nodes: context.nodes,
        depth: completed,
    }
}

pub(crate) fn choose(
    view: &BotView,
    cfg: SearchConfig,
    cancel: Option<&AtomicBool>,
) -> SearchResult {
    choose_with_catalog(view, cfg, None, cancel)
}

pub(crate) fn choose_with_catalog(
    view: &BotView,
    cfg: SearchConfig,
    catalog: Option<&CardCatalog>,
    cancel: Option<&AtomicBool>,
) -> SearchResult {
    let report = analyze_with_catalog(view, cfg, catalog, cancel);
    let temperature = profile(cfg.difficulty).temperature;
    let mut rng = seeded_rng(cfg.seed ^ 0x79e6_e4a2_d6bb_8269);
    let selected = if cfg.difficulty == AiDifficulty::Novice
        && let MatchPhase::SelectBattleTarget {
            pending_targets, ..
        } = &view.phase
    {
        let last = *pending_targets.last().expect("pending target");
        report
            .ranked
            .iter()
            .find(|item| item.action == MoveAction::SelectBattleTarget { defender_pos: last })
            .expect("last legal target")
    } else if temperature > 0.0 {
        // Gumbel-max gives each action a softmax probability at this temperature.
        report
            .ranked
            .iter()
            .map(|item| {
                let u = (f64::from(rng.next_u32()) + 0.5) / (f64::from(u32::MAX) + 1.0);
                (item, item.score - temperature * (-u.ln()).ln())
            })
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .expect("ranked action")
            .0
    } else {
        &report.ranked[0]
    };
    SearchResult {
        best_action: selected.action,
        eval_cp: selected.cp(),
        expected_win_prob: selected.win as f32,
        nodes: report.nodes,
        depth: report.depth,
        pv: selected.pv.clone(),
    }
}

pub(crate) fn multi_pv(
    view: &BotView,
    cfg: SearchConfig,
    catalog: Option<&CardCatalog>,
    max_lines: usize,
) -> MultiPvReport {
    let report = analyze_with_catalog(view, cfg, catalog, None);
    let lines = report
        .ranked
        .into_iter()
        .take(max_lines.max(1))
        .map(|item| MultiPvLine {
            eval_cp: item.cp(),
            action: item.action,
            expected_win_prob: item.win as f32,
            pv: item.pv,
        })
        .collect();
    MultiPvReport {
        lines,
        nodes: report.nodes,
        depth: report.depth,
    }
}

pub(crate) fn evaluate(view: &BotView) -> i32 {
    evaluate_with_catalog(view, None)
}

pub(crate) fn evaluate_with_catalog(view: &BotView, catalog: Option<&CardCatalog>) -> i32 {
    let belief = Belief::with_catalog(view, catalog);
    let mut rng = seeded_rng(0);
    let cfg = SearchConfig {
        time_budget_ms: 0,
        ..SearchConfig::default()
    };
    let mut context = Context::new(view.side, cfg, None);
    let mut total = 0.0;
    for _ in 0..8 {
        let board = belief.sample(&mut rng);
        total += context
            .alphabeta(&board, 0, 0, V_MIN, V_MAX)
            .expect("unlimited evaluation")
            .cp;
    }
    (total / 8.0).round() as i32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{card, selection_game};
    use tmt_core::MatchState;

    /// Reference naive full-width Expectimax (no alpha-beta, no Star1/Star2, no TT)
    /// used to verify exact equivalence of the pruned search.
    fn naive_expectimax(board: &FastBoard, side: Owner, depth: u8, nodes: &mut u64) -> Value {
        *nodes += 1;
        match board.phase {
            Phase::Finished => eval::position(board, side),
            Phase::Place if depth == 0 => eval::position(board, side),
            Phase::Battle { .. } => {
                let mut expected = Value::default();
                for (p, after) in board.battle_outcomes_stack().iter() {
                    let rem = depth.saturating_sub(u8::from(board.turn != after.turn));
                    let v = naive_expectimax(after, side, rem, nodes);
                    expected.accumulate(*p, v);
                }
                expected
            }
            Phase::Place | Phase::Select(_) => {
                let maximizing = board.turn == side;
                let mut best: Option<Value> = None;
                for &action in board.legal_actions_stack().as_slice() {
                    let after = board.apply(action);
                    let rem = depth.saturating_sub(u8::from(board.turn != after.turn));
                    let v = naive_expectimax(&after, side, rem, nodes);
                    let better = best.is_none_or(|old| {
                        if maximizing {
                            v.cp > old.cp
                        } else {
                            v.cp < old.cp
                        }
                    });
                    if better {
                        best = Some(v);
                    }
                }
                best.expect("legal action")
            }
        }
    }

    #[test]
    fn searches_all_target_orders_and_prefers_the_combo() {
        let (mut state, actions) = selection_game();
        for action in actions {
            state.apply_action(action).unwrap();
        }
        let view = state.bot_view(state.turn());
        assert_eq!(view.legal_moves().len(), 2);
        let cfg = SearchConfig {
            difficulty: AiDifficulty::Master,
            max_depth: 1,
            time_budget_ms: 0,
            seed: 23,
        };
        let report = analyze(&view, cfg, None);
        assert_eq!(report.depth, 1);
        assert_eq!(report.ranked.len(), 2);
        assert_eq!(
            report.ranked[0].action,
            MoveAction::SelectBattleTarget { defender_pos: 1 }
        );
        assert!(report.ranked[0].score > report.ranked[1].score + 100.0);
        let novice = choose(
            &view,
            SearchConfig {
                difficulty: AiDifficulty::Novice,
                ..cfg
            },
            None,
        );
        assert_eq!(
            novice.best_action,
            MoveAction::SelectBattleTarget { defender_pos: 2 }
        );
    }

    #[test]
    fn stopped_search_still_returns_legal_action() {
        let (state, _) = selection_game();
        let view = state.bot_view(state.turn());
        let stop = AtomicBool::new(true);
        let result = choose(&view, SearchConfig::default(), Some(&stop));
        assert!(view.legal_moves().contains(&result.best_action));
        assert_eq!(result.pv[0], result.best_action);
        assert_eq!(result.depth, 0);
    }

    #[test]
    fn avoids_placement_that_loses_and_flips_a_friendly_card() {
        let filler = card(0, 0, 0);
        let mut hands = [[filler; 5]; 2];
        hands[0][2] = card(0, 0, 0b0000_0101);
        hands[1][0] = card(0, 0, 0b0001_0000);
        let mut state = MatchState::with_layout(9, hands, &[], Owner::Player).unwrap();
        for (hand_slot, pos) in [(0, 6), (0, 1), (1, 7), (1, 15)] {
            state
                .apply_action(MoveAction::PlaceCard { hand_slot, pos })
                .unwrap();
        }
        let view = state.bot_view(Owner::Player);
        let cfg = SearchConfig {
            difficulty: AiDifficulty::Master,
            time_budget_ms: 0,
            max_depth: 1,
            seed: 15,
        };
        let report = analyze(&view, cfg, None);
        let risky = MoveAction::PlaceCard {
            hand_slot: 2,
            pos: 5,
        };
        let bad = report
            .ranked
            .iter()
            .find(|item| item.action == risky)
            .unwrap();
        assert_ne!(report.ranked[0].action, risky);
        assert!(report.ranked[0].score - bad.score > 300.0);
    }

    #[test]
    fn star_pruned_search_matches_naive_expectimax_exactly() {
        // Construct a tactical endgame with battles, combos, and target selection.
        let mut hands = [
            [
                card(120, 80, 0b0101_0101),
                card(90, 110, 0b1010_1010),
                card(180, 60, 0b0000_1111),
                card(70, 90, 0b1111_0000),
                card(150, 120, 0b0011_0011),
            ],
            [
                card(100, 100, 0b0101_0101),
                card(140, 70, 0b1010_1010),
                card(80, 130, 0b0011_1100),
                card(160, 90, 0b1100_0011),
                card(110, 110, 0b1111_1111),
            ],
        ];
        hands[0][4].card_type = tmt_core::CardType::M;
        hands[1][4].card_type = tmt_core::CardType::X;
        let mut state =
            MatchState::with_layout(42, hands, &[0, 3, 12, 15, 7], Owner::Player).unwrap();
        // Play 6 moves so 4 plies remain (a full tactical endgame).
        for (slot, pos) in [(0, 1), (0, 2), (1, 5), (1, 6), (2, 9), (2, 10)] {
            state
                .apply_action(MoveAction::PlaceCard {
                    hand_slot: slot,
                    pos,
                })
                .unwrap();
            while let MatchPhase::SelectBattleTarget {
                pending_targets, ..
            } = state.phase()
            {
                let target = pending_targets[0];
                state
                    .apply_action(MoveAction::SelectBattleTarget {
                        defender_pos: target,
                    })
                    .unwrap();
            }
        }
        let view = state.bot_view(state.turn());
        let board = Belief::new(&view).sample(&mut seeded_rng(11));

        for depth in 1..=3 {
            let mut naive_nodes = 0u64;
            let expected = naive_expectimax(&board, view.side, depth, &mut naive_nodes);

            let cfg = SearchConfig {
                difficulty: AiDifficulty::Master,
                time_budget_ms: 0,
                max_depth: depth,
                seed: 11,
            };
            let mut ctx = Context::new(view.side, cfg, None);
            let actual = ctx
                .alphabeta(&board, depth, 0, V_MIN, V_MAX)
                .expect("unlimited search");

            assert!(
                (actual.cp - expected.cp).abs() < 1e-5,
                "depth {depth}: star/ab cp {} != naive cp {}",
                actual.cp,
                expected.cp
            );
            if depth >= 2 {
                assert!(
                    ctx.nodes < naive_nodes,
                    "depth {depth}: expected pruning to visit fewer nodes ({} vs naive {})",
                    ctx.nodes,
                    naive_nodes
                );
            }
        }
    }

    #[test]
    fn pruning_significantly_reduces_nodes_and_time_at_depth_3() {
        let hands = [
            [
                card(110, 90, 0b0101_0101),
                card(130, 80, 0b0011_0011),
                card(95, 115, 0b1100_1100),
                card(160, 70, 0b0001_1100),
                card(140, 100, 0b1010_0101),
            ],
            [
                card(120, 100, 0b0101_0101),
                card(85, 125, 0b1010_1010),
                card(150, 85, 0b0011_1100),
                card(100, 95, 0b1100_0011),
                card(135, 110, 0b0111_0111),
            ],
        ];
        let mut state =
            MatchState::with_layout(77, hands, &[0, 3, 12, 15, 8], Owner::Player).unwrap();
        for (slot, pos) in [(0, 5), (0, 6), (1, 9), (1, 10), (2, 1), (2, 2)] {
            state
                .apply_action(MoveAction::PlaceCard {
                    hand_slot: slot,
                    pos,
                })
                .unwrap();
            while let MatchPhase::SelectBattleTarget {
                pending_targets, ..
            } = state.phase()
            {
                let target = pending_targets[0];
                state
                    .apply_action(MoveAction::SelectBattleTarget {
                        defender_pos: target,
                    })
                    .unwrap();
            }
        }
        let view = state.bot_view(state.turn());
        let board = Belief::new(&view).sample(&mut seeded_rng(5));

        let mut naive_nodes = 0u64;
        let t_naive = Instant::now();
        let naive_val = naive_expectimax(&board, view.side, 3, &mut naive_nodes);
        let naive_elapsed = t_naive.elapsed();

        let cfg = SearchConfig {
            difficulty: AiDifficulty::Master,
            time_budget_ms: 0,
            max_depth: 3,
            seed: 5,
        };
        let t_pruned = Instant::now();
        let mut ctx = Context::new(view.side, cfg, None);
        let pruned_val = ctx.alphabeta(&board, 3, 0, V_MIN, V_MAX).unwrap();
        let pruned_elapsed = t_pruned.elapsed();

        assert!((pruned_val.cp - naive_val.cp).abs() < 1e-5);
        assert!(
            ctx.nodes * 2 < naive_nodes,
            "expected >2x node reduction: pruned={} naive={} (pruned {:?} vs naive {:?})",
            ctx.nodes,
            naive_nodes,
            pruned_elapsed,
            naive_elapsed
        );
    }

    #[test]
    fn multi_pv_returns_sorted_top_k_lines_with_valid_pvs() {
        let (mut state, actions) = selection_game();
        for action in actions {
            state.apply_action(action).unwrap();
        }
        let view = state.bot_view(state.turn());
        let cfg = SearchConfig {
            difficulty: AiDifficulty::Master,
            time_budget_ms: 0,
            max_depth: 2,
            seed: 23,
        };
        let report = multi_pv(&view, cfg, None, 2);
        assert_eq!(report.lines.len(), 2);
        assert!(report.lines[0].eval_cp >= report.lines[1].eval_cp);
        assert_eq!(report.lines[0].pv[0], report.lines[0].action);
        assert_eq!(report.lines[1].pv[0], report.lines[1].action);
        assert!(report.depth >= 1);
    }
}
