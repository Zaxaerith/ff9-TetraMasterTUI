// SPDX-License-Identifier: GPL-3.0-only

use tmt_core::{CardInstance, HAND_SIZE, MatchPhase, MatchState, Owner};

use crate::tt::mix;
use crate::{SearchConfig, SearchResult, choose_action};

#[derive(Clone, Copy, Debug)]
pub struct ArenaConfig {
    pub games: usize,
    pub bots: [SearchConfig; 2],
    pub seed: u64,
}

#[derive(Clone, Debug)]
pub struct ArenaDecision {
    pub side: Owner,
    pub result: SearchResult,
}

#[derive(Clone, Debug)]
pub struct ArenaGame {
    pub seed: u32,
    pub first_bot_side: Owner,
    /// Score in core Player/Opponent order.
    pub score: [u8; 2],
    pub winner: Option<Owner>,
    pub decisions: Vec<ArenaDecision>,
}

/// Offline paired-seating self-play. No match RNG state or hidden hand is
/// passed into either bot; each receives its own projected view.
pub fn self_play(hands: [[CardInstance; HAND_SIZE]; 2], cfg: ArenaConfig) -> Vec<ArenaGame> {
    (0..cfg.games)
        .map(|game| {
            let seed = mix(cfg.seed.wrapping_add((game / 2) as u64)) as u32;
            let first_bot_side = Owner::ALL[game % 2];
            let seating = if first_bot_side == Owner::Player {
                hands
            } else {
                [hands[1], hands[0]]
            };
            let mut state = MatchState::new(seed, seating);
            let mut decisions = Vec::new();
            loop {
                if let MatchPhase::Finished(outcome) = state.phase() {
                    break ArenaGame {
                        seed,
                        first_bot_side,
                        score: state.score(),
                        winner: outcome.winner(),
                        decisions,
                    };
                }
                let side = state.turn();
                let bot = usize::from(side != first_bot_side);
                let mut search = cfg.bots[bot];
                search.seed = mix(search.seed ^ u64::from(seed) ^ decisions.len() as u64);
                let result = choose_action(&state.bot_view(side), search);
                state
                    .apply_action(result.best_action)
                    .expect("bot returned legal action");
                decisions.push(ArenaDecision { side, result });
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AiDifficulty;
    use crate::fixtures::card;

    #[test]
    fn paired_games_complete_with_both_seatings() {
        let search = SearchConfig {
            difficulty: AiDifficulty::Novice,
            max_depth: 1,
            time_budget_ms: 0,
            seed: 0,
        };
        let games = self_play(
            [[card(0, 0, 0); 5]; 2],
            ArenaConfig {
                games: 2,
                bots: [search; 2],
                seed: 9,
            },
        );
        assert_eq!(games[0].seed, games[1].seed);
        assert_eq!(games[0].first_bot_side, Owner::Player);
        assert_eq!(games[1].first_bot_side, Owner::Opponent);
        for game in games {
            assert_eq!(game.score, [5, 5]);
            assert_eq!(game.winner, None);
            assert_eq!(game.decisions.len(), 10);
        }
    }
}
