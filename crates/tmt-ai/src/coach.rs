// SPDX-License-Identifier: GPL-3.0-only

use tmt_core::{MatchState, MoveAction};

use crate::search::analyze;
use crate::{CoachMoveFeedback, CoachTag, SearchConfig};

/// Grade the centipoint loss on a common Multi-PV search iteration.
pub fn classify(delta_cp: i32) -> CoachTag {
    match delta_cp {
        ..=0 => CoachTag::Best,
        1..=25 => CoachTag::Good,
        26..=75 => CoachTag::Inaccuracy,
        76..=150 => CoachTag::Mistake,
        _ => CoachTag::Blunder,
    }
}

pub(crate) fn scan(
    initial_state: &MatchState,
    actions: &[MoveAction],
    cfg: SearchConfig,
) -> Vec<CoachMoveFeedback> {
    let mut state = initial_state.clone();
    let mut feedback = Vec::with_capacity(actions.len());
    for (ply, &played_action) in actions.iter().enumerate() {
        let view = state.bot_view(state.turn());
        let report = analyze(&view, cfg, None);
        let best = &report.ranked[0];
        let played = report
            .ranked
            .iter()
            .find(|item| item.action == played_action)
            .expect("replay contains a legal action");
        let delta_cp = best.cp() - played.cp();
        feedback.push(CoachMoveFeedback {
            ply,
            played_action,
            best_action: best.action,
            played_cp: played.cp(),
            best_cp: best.cp(),
            delta_cp,
            tag: classify(delta_cp),
        });
        state
            .apply_action(played_action)
            .expect("legal replay action");
    }
    feedback
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AiDifficulty;
    use crate::fixtures::selection_game;

    #[test]
    fn grades_actual_selection_and_preserves_initial_state() {
        let (mut initial, actions) = selection_game();
        for action in actions {
            initial.apply_action(action).unwrap();
        }
        let cfg = SearchConfig {
            difficulty: AiDifficulty::Master,
            time_budget_ms: 0,
            max_depth: 1,
            seed: 23,
        };
        let bad = MoveAction::SelectBattleTarget { defender_pos: 2 };
        let good = MoveAction::SelectBattleTarget { defender_pos: 1 };
        let before = initial.clone();
        let feedback = scan(&initial, &[bad], cfg);
        assert_eq!(feedback[0].ply, 0);
        assert_eq!(feedback[0].played_action, bad);
        assert_eq!(feedback[0].best_action, good);
        assert!(matches!(
            feedback[0].tag,
            CoachTag::Mistake | CoachTag::Blunder
        ));
        assert_eq!(
            feedback[0].delta_cp,
            feedback[0].best_cp - feedback[0].played_cp
        );
        assert_eq!(scan(&initial, &[good], cfg)[0].tag, CoachTag::Best);
        assert_eq!(initial, before);
    }

    #[test]
    fn grade_boundaries() {
        assert_eq!(classify(0), CoachTag::Best);
        assert_eq!(classify(25), CoachTag::Good);
        assert_eq!(classify(26), CoachTag::Inaccuracy);
        assert_eq!(classify(76), CoachTag::Mistake);
        assert_eq!(classify(151), CoachTag::Blunder);
    }
}
