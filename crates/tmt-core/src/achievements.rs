// SPDX-License-Identifier: GPL-3.0-only
//! Persistent achievement evaluation from authoritative match and career events.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::cards::CARD_COUNT;
use crate::career::{COLLECTOR_MAX, Inventory};
use crate::rules::CaptureCause;
use crate::state::{MatchError, MatchEvent, MatchOutcome, MatchPhase, MatchState};
use crate::types::{CardType, Owner};
use crate::world::WorldCatalog;

pub const ACHIEVEMENT_COUNT: usize = 9;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AchievementId {
    FirstWin,
    FirstPerfect,
    ComboFour,
    FirstX,
    FirstA,
    TrenoChampion,
    PhantomMasters,
    FullCollection,
    TheCollector,
}

impl AchievementId {
    pub const ALL: [Self; ACHIEVEMENT_COUNT] = [
        Self::FirstWin,
        Self::FirstPerfect,
        Self::ComboFour,
        Self::FirstX,
        Self::FirstA,
        Self::TrenoChampion,
        Self::PhantomMasters,
        Self::FullCollection,
        Self::TheCollector,
    ];
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AchievementProgress {
    unlocked: BTreeSet<AchievementId>,
    defeated_phantoms: BTreeSet<String>,
    tournament_rounds_won: usize,
}

impl AchievementProgress {
    pub fn unlocked(&self) -> &BTreeSet<AchievementId> {
        &self.unlocked
    }

    pub fn defeated_phantoms(&self) -> &BTreeSet<String> {
        &self.defeated_phantoms
    }

    pub const fn tournament_rounds_won(&self) -> usize {
        self.tournament_rounds_won
    }

    pub fn is_unlocked(&self, achievement: AchievementId) -> bool {
        self.unlocked.contains(&achievement)
    }

    fn unlock(&mut self, achievement: AchievementId, newly_unlocked: &mut Vec<AchievementId>) {
        if self.unlocked.insert(achievement) {
            newly_unlocked.push(achievement);
        }
    }

    /// A PS1 combo count includes its battle loser and the subsequent one-hop
    /// captures. White captures and separate battles start separate counts.
    pub fn record_events(
        &mut self,
        state: &MatchState,
        events: &[MatchEvent],
    ) -> Vec<AchievementId> {
        let mut unlocked = Vec::new();
        let mut combo = 0;
        for event in events {
            match event {
                MatchEvent::Battle(_) => combo = 0,
                MatchEvent::Capture(capture) => match capture.cause {
                    CaptureCause::Battle if capture.to == Owner::Player => combo = 1,
                    CaptureCause::Combo if capture.to == Owner::Player => {
                        combo += 1;
                        if combo >= 4 {
                            self.unlock(AchievementId::ComboFour, &mut unlocked);
                        }
                    }
                    _ => combo = 0,
                },
                MatchEvent::TypeUpgrade { pos, to, .. } => {
                    let owner = state.board()[usize::from(*pos)]
                        .occupied()
                        .expect("upgraded card")
                        .origin
                        .owner;
                    if owner == Owner::Player {
                        match to {
                            CardType::X => self.unlock(AchievementId::FirstX, &mut unlocked),
                            CardType::A => self.unlock(AchievementId::FirstA, &mut unlocked),
                            _ => {}
                        }
                    }
                }
            }
        }
        unlocked
    }

    pub fn record_match(
        &mut self,
        state: &MatchState,
        opponent_id: Option<&str>,
        world: &WorldCatalog,
    ) -> Result<Vec<AchievementId>, MatchError> {
        let MatchPhase::Finished(outcome) = state.phase() else {
            return Err(MatchError::MatchNotFinished);
        };
        let mut unlocked = Vec::new();
        let won = outcome.winner() == Some(Owner::Player);
        if won {
            self.unlock(AchievementId::FirstWin, &mut unlocked);
            if matches!(outcome, MatchOutcome::PerfectSweep { .. }) {
                self.unlock(AchievementId::FirstPerfect, &mut unlocked);
            }
        }
        if let Some(id) = opponent_id {
            if won
                && let Some(memoria) = world.region("memoria")
                && memoria.npcs.iter().any(|npc| npc.id == id)
            {
                self.defeated_phantoms.insert(id.to_owned());
                if memoria.npcs.len() == 5
                    && memoria
                        .npcs
                        .iter()
                        .all(|npc| self.defeated_phantoms.contains(&npc.id))
                {
                    self.unlock(AchievementId::PhantomMasters, &mut unlocked);
                }
            }
            if let Some(round) = world.tournament.rounds.get(self.tournament_rounds_won)
                && round.opponent_ids.iter().any(|opponent| opponent == id)
            {
                if won {
                    self.tournament_rounds_won += 1;
                    if self.tournament_rounds_won == world.tournament.rounds.len() {
                        self.unlock(AchievementId::TrenoChampion, &mut unlocked);
                    }
                } else if outcome.winner().is_some() {
                    self.tournament_rounds_won = 0;
                }
            }
        }
        Ok(unlocked)
    }

    pub fn record_inventory(&mut self, inventory: &Inventory) -> Vec<AchievementId> {
        let mut unlocked = Vec::new();
        let kinds: BTreeSet<_> = inventory
            .cards()
            .iter()
            .map(|card| card.species_id)
            .collect();
        if kinds.len() == CARD_COUNT {
            self.unlock(AchievementId::FullCollection, &mut unlocked);
        }
        if inventory.collector_level().points == COLLECTOR_MAX {
            self.unlock(AchievementId::TheCollector, &mut unlocked);
        }
        unlocked
    }
}
