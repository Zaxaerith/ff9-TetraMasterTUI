// SPDX-License-Identifier: GPL-3.0-only
//! Non-blocking frame-clock presentation state machine (`presenter.rs`).
//!
//! Zero `thread::sleep`: advances strictly from `dt: Duration` scaled by `AnimSpeed`.
//! Drives:
//! 1. `CoinToss` (`coin_player.px` / `coin_enemy.px` flip)
//! 2. `CardPlace` highlight
//! 3. `BattleClash` live countdown (`atk_stat -> atk_rem` vs `def_stat -> def_rem`)
//! 4. `TypeUpgradeFlash` (`★ TYPE UP! P → X` / `X → A`)
//! 5. `CaptureFlip` horizontal squeeze + `★ COMBO! (×N)` banner
//! 6. `MatchBanner` end-of-match overlay

use crate::input::AnimSpeed;
use std::collections::VecDeque;
use std::time::Duration;
use tmt_core::{
    BattleEvent, CaptureCause, CaptureEvent, CardType, MatchEvent, MatchOutcome, Owner,
};

#[derive(Debug, Clone)]
pub enum AnimStage {
    CoinToss {
        first: Owner,
        elapsed_ms: u64,
        duration_ms: u64,
    },
    CardPlace {
        pos: u8,
        elapsed_ms: u64,
        duration_ms: u64,
    },
    BattleClash {
        event: BattleEvent,
        elapsed_ms: u64,
        duration_ms: u64,
    },
    TypeUpgradeFlash {
        pos: u8,
        from: CardType,
        to: CardType,
        elapsed_ms: u64,
        duration_ms: u64,
    },
    CaptureFlip {
        captures: Vec<CaptureEvent>,
        combo_count: usize,
        elapsed_ms: u64,
        duration_ms: u64,
    },
    MatchBanner {
        outcome: MatchOutcome,
        elapsed_ms: u64,
        duration_ms: u64,
    },
}

impl AnimStage {
    pub fn progress(&self) -> f32 {
        let (elapsed, dur) = match self {
            Self::CoinToss {
                elapsed_ms,
                duration_ms,
                ..
            }
            | Self::CardPlace {
                elapsed_ms,
                duration_ms,
                ..
            }
            | Self::BattleClash {
                elapsed_ms,
                duration_ms,
                ..
            }
            | Self::TypeUpgradeFlash {
                elapsed_ms,
                duration_ms,
                ..
            }
            | Self::CaptureFlip {
                elapsed_ms,
                duration_ms,
                ..
            }
            | Self::MatchBanner {
                elapsed_ms,
                duration_ms,
                ..
            } => (*elapsed_ms, *duration_ms),
        };
        if dur == 0 {
            1.0
        } else {
            (elapsed as f32 / dur as f32).clamp(0.0, 1.0)
        }
    }

    fn advance(&mut self, dt_ms: u64) -> bool {
        let (elapsed, dur) = match self {
            Self::CoinToss {
                elapsed_ms,
                duration_ms,
                ..
            }
            | Self::CardPlace {
                elapsed_ms,
                duration_ms,
                ..
            }
            | Self::BattleClash {
                elapsed_ms,
                duration_ms,
                ..
            }
            | Self::TypeUpgradeFlash {
                elapsed_ms,
                duration_ms,
                ..
            }
            | Self::CaptureFlip {
                elapsed_ms,
                duration_ms,
                ..
            }
            | Self::MatchBanner {
                elapsed_ms,
                duration_ms,
                ..
            } => (elapsed_ms, *duration_ms),
        };
        *elapsed = elapsed.saturating_add(dt_ms);
        *elapsed >= dur
    }
}

#[derive(Debug, Default)]
pub struct Presenter {
    queue: VecDeque<AnimStage>,
    current: Option<AnimStage>,
}

impl Presenter {
    pub fn new() -> Self {
        Self::default()
    }

    #[allow(dead_code)]
    pub fn clear(&mut self) {
        self.queue.clear();
        self.current = None;
    }

    pub fn is_busy(&self) -> bool {
        self.current.is_some() || !self.queue.is_empty()
    }

    pub fn current(&self) -> Option<&AnimStage> {
        self.current.as_ref()
    }

    pub fn push_coin_toss(&mut self, first: Owner, speed: AnimSpeed) {
        let dur = speed.scale_ms(520);
        if dur == 0 {
            return;
        }
        self.push_stage(AnimStage::CoinToss {
            first,
            elapsed_ms: 0,
            duration_ms: dur,
        });
    }

    pub fn push_card_place(&mut self, pos: u8, speed: AnimSpeed) {
        let dur = speed.scale_ms(160);
        if dur == 0 {
            return;
        }
        self.push_stage(AnimStage::CardPlace {
            pos,
            elapsed_ms: 0,
            duration_ms: dur,
        });
    }

    pub fn push_match_events(&mut self, events: &[MatchEvent], speed: AnimSpeed) {
        if speed == AnimSpeed::Instant {
            return;
        }
        let mut pending_captures: Vec<CaptureEvent> = Vec::new();
        let flush_captures = |buf: &mut Vec<CaptureEvent>, this: &mut Self| {
            if buf.is_empty() {
                return;
            }
            let captures = std::mem::take(buf);
            let combo_count = captures
                .iter()
                .filter(|c| c.cause == CaptureCause::Combo)
                .count();
            this.push_stage(AnimStage::CaptureFlip {
                captures,
                combo_count,
                elapsed_ms: 0,
                duration_ms: speed.scale_ms(260),
            });
        };

        for &ev in events {
            match ev {
                MatchEvent::Battle(battle) => {
                    flush_captures(&mut pending_captures, self);
                    self.push_stage(AnimStage::BattleClash {
                        event: battle,
                        elapsed_ms: 0,
                        duration_ms: speed.scale_ms(650),
                    });
                }
                MatchEvent::TypeUpgrade { pos, from, to } => {
                    flush_captures(&mut pending_captures, self);
                    self.push_stage(AnimStage::TypeUpgradeFlash {
                        pos,
                        from,
                        to,
                        elapsed_ms: 0,
                        duration_ms: speed.scale_ms(440),
                    });
                }
                MatchEvent::Capture(cap) => {
                    pending_captures.push(cap);
                }
            }
        }
        flush_captures(&mut pending_captures, self);
    }

    pub fn push_match_banner(&mut self, outcome: MatchOutcome, speed: AnimSpeed) {
        let dur = speed.scale_ms(520);
        if dur == 0 {
            return;
        }
        self.push_stage(AnimStage::MatchBanner {
            outcome,
            elapsed_ms: 0,
            duration_ms: dur,
        });
    }

    fn push_stage(&mut self, stage: AnimStage) {
        if self.current.is_none() {
            self.current = Some(stage);
        } else {
            self.queue.push_back(stage);
        }
    }

    /// Advance animation clock by `dt`.
    pub fn tick(&mut self, dt: Duration) {
        let dt_ms = dt.as_millis() as u64;
        if let Some(stage) = &mut self.current {
            if stage.advance(dt_ms) {
                self.current = self.queue.pop_front();
            }
        } else if let Some(next) = self.queue.pop_front() {
            self.current = Some(next);
        }
    }

    /// Skip the current stage immediately (e.g. when the player presses Confirm).
    pub fn skip_current(&mut self) {
        self.current = self.queue.pop_front();
    }

    /// Return horizontal squeeze factor for cell `pos` if it is currently flipping.
    pub fn cell_squeeze(&self, pos: u8) -> f32 {
        if let Some(AnimStage::CaptureFlip { captures, .. }) = &self.current
            && captures.iter().any(|c| c.pos == pos)
        {
            let p = self.current.as_ref().unwrap().progress();
            // 1.0 -> 0.15 at midpoint -> 1.0
            let dist = (p - 0.5).abs() * 2.0;
            return 0.15 + 0.85 * dist;
        }
        1.0
    }

    /// Return interpolated live battle countdown value for `pos` during `BattleClash`.
    pub fn battle_countdown(&self, pos: u8) -> Option<(u8, bool)> {
        if let Some(AnimStage::BattleClash { event, .. }) = &self.current {
            let p = self.current.as_ref().unwrap().progress();
            if pos == event.attacker_pos {
                let cur = lerp_u8(event.atk_stat, event.atk_rem, p);
                return Some((cur, true));
            }
            if pos == event.defender_pos {
                let cur = lerp_u8(event.def_stat, event.def_rem, p);
                return Some((cur, false));
            }
        }
        None
    }
}

fn lerp_u8(start: u8, end: u8, t: f32) -> u8 {
    let s = f32::from(start);
    let e = f32::from(end);
    (s + (e - s) * t.clamp(0.0, 1.0)).round() as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presenter_advances_and_instant_mode_is_zero_delay() {
        let mut p = Presenter::new();
        p.push_coin_toss(Owner::Player, AnimSpeed::Instant);
        assert!(!p.is_busy());

        p.push_coin_toss(Owner::Player, AnimSpeed::Normal);
        assert!(p.is_busy());
        p.tick(Duration::from_millis(600));
        assert!(!p.is_busy());
    }
}
