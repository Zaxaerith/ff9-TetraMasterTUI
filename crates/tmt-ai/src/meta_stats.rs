// SPDX-License-Identifier: GPL-3.0-only

use crate::arena::ArenaGame;
use crate::belief::lower_cvar;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MetaStats {
    pub games: usize,
    pub wins: usize,
    pub draws: usize,
    pub losses: usize,
    pub mean_margin: f64,
    pub margin_cvar: f64,
    pub mean_predicted_win: f64,
    pub brier_score: f64,
    pub mean_nodes: f64,
    pub mean_depth: f64,
}

/// Aggregate results for bot zero in both seatings. A draw is a non-win
/// when calculating the binary win-probability Brier score.
pub fn summarize(games: &[ArenaGame], tail_fraction: f64) -> Option<MetaStats> {
    if games.is_empty() {
        return None;
    }
    let mut wins = 0;
    let mut draws = 0;
    let mut margins = Vec::with_capacity(games.len());
    let mut probabilities = 0.0;
    let mut squared_error = 0.0;
    let mut nodes = 0.0;
    let mut depths = 0.0;
    let mut decisions = 0;
    for game in games {
        let side = game.first_bot_side;
        let won = game.winner == Some(side);
        wins += usize::from(won);
        draws += usize::from(game.winner.is_none());
        margins
            .push(f64::from(game.score[side.index()]) - f64::from(game.score[side.flip().index()]));
        for decision in game
            .decisions
            .iter()
            .filter(|decision| decision.side == side)
        {
            let p = f64::from(decision.result.expected_win_prob);
            probabilities += p;
            squared_error += (p - f64::from(u8::from(won))).powi(2);
            nodes += decision.result.nodes as f64;
            depths += f64::from(decision.result.depth);
            decisions += 1;
        }
    }
    let (mean_predicted_win, brier_score, mean_nodes, mean_depth) = if decisions == 0 {
        (0.0, 0.0, 0.0, 0.0)
    } else {
        let n = decisions as f64;
        (probabilities / n, squared_error / n, nodes / n, depths / n)
    };
    Some(MetaStats {
        games: games.len(),
        wins,
        draws,
        losses: games.len() - wins - draws,
        mean_margin: margins.iter().sum::<f64>() / games.len() as f64,
        margin_cvar: lower_cvar(&margins, tail_fraction),
        mean_predicted_win,
        brier_score,
        mean_nodes,
        mean_depth,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SearchResult;
    use crate::arena::ArenaDecision;
    use tmt_core::{MoveAction, Owner};

    #[test]
    fn summarizes_both_seatings_and_tail_risk() {
        let game = |side, score, winner, p| ArenaGame {
            seed: 0,
            first_bot_side: side,
            score,
            winner,
            decisions: vec![ArenaDecision {
                side,
                result: SearchResult {
                    best_action: MoveAction::PlaceCard {
                        hand_slot: 0,
                        pos: 0,
                    },
                    eval_cp: 0,
                    expected_win_prob: p,
                    nodes: 12,
                    depth: 2,
                    pv: vec![],
                },
            }],
        };
        let games = [
            game(Owner::Player, [6, 4], Some(Owner::Player), 0.75),
            game(Owner::Opponent, [8, 2], Some(Owner::Player), 0.5),
        ];
        let stats = summarize(&games, 0.5).unwrap();
        assert_eq!((stats.wins, stats.losses, stats.draws), (1, 1, 0));
        assert_eq!(stats.mean_margin, -2.0);
        assert_eq!(stats.margin_cvar, -6.0);
        assert_eq!(stats.brier_score, 0.15625);
    }

    #[test]
    fn zero_decisions_returns_zeros_without_nan() {
        let games = [ArenaGame {
            seed: 0,
            first_bot_side: Owner::Player,
            score: [5, 5],
            winner: None,
            decisions: Vec::new(),
        }];
        let stats = summarize(&games, 0.5).unwrap();
        assert_eq!(stats.mean_predicted_win, 0.0);
        assert_eq!(stats.brier_score, 0.0);
        assert_eq!(stats.mean_nodes, 0.0);
        assert_eq!(stats.mean_depth, 0.0);
        assert!(!stats.brier_score.is_nan());
    }
}
