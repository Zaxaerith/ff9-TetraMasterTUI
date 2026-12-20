// SPDX-License-Identifier: GPL-3.0-only

use serde::{Deserialize, Serialize};

use crate::cards::CardInstance;
use crate::rng::Mulberry32;
use crate::types::{CardType, Owner};

pub fn effective_stats(attacker: CardInstance, defender: CardInstance) -> (u8, u8) {
    let (attack, defense) = match attacker.card_type {
        CardType::P => (attacker.atk, defender.pdef),
        CardType::M => (attacker.atk, defender.mdef),
        CardType::X => (attacker.atk, defender.pdef.min(defender.mdef)),
        CardType::A => (attacker.max_stat(), defender.min_stat()),
    };
    (attack.max(1), defense.max(1))
}

/// Probability of a strict attacker win under the original remainder rolls.
pub fn attacker_win_probability(attack: u8, defense: u8) -> f64 {
    let a = f64::from(attack.max(1));
    let d = f64::from(defense.max(1));
    if a <= d {
        (a - 1.0) / (2.0 * d)
    } else {
        1.0 - (d + 1.0) / (2.0 * a)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BattleEvent {
    pub attacker_pos: u8,
    pub defender_pos: u8,
    pub atk_stat: u8,
    pub def_stat: u8,
    /// Amount removed from the displayed starting value.
    pub atk_roll: u8,
    pub def_roll: u8,
    pub atk_rem: u8,
    pub def_rem: u8,
    pub attacker_won: bool,
}

pub fn roll_battle(
    rng: &mut Mulberry32,
    attacker_pos: u8,
    defender_pos: u8,
    attacker: CardInstance,
    defender: CardInstance,
) -> BattleEvent {
    let (atk_stat, def_stat) = effective_stats(attacker, defender);
    let atk_rem = rng.next_u32_bound(u32::from(atk_stat)) as u8;
    let def_rem = rng.next_u32_bound(u32::from(def_stat)) as u8;
    BattleEvent {
        attacker_pos,
        defender_pos,
        atk_stat,
        def_stat,
        atk_roll: atk_stat - atk_rem,
        def_roll: def_stat - def_rem,
        atk_rem,
        def_rem,
        // Equal remainders award the battle to the defender.
        attacker_won: atk_rem > def_rem,
    }
}

/// Check promotion after each individual battle won.
pub fn upgrade_card_type(card: &mut CardInstance, rng: &mut Mulberry32) {
    match card.card_type {
        CardType::P | CardType::M if rng.next_u32() & 0x3F == 0 => card.card_type = CardType::X,
        CardType::X if rng.next_u32() & 0x7F == 0 => card.card_type = CardType::A,
        _ => {}
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CaptureCause {
    Battle,
    Combo,
    ArrowCapture,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptureEvent {
    pub pos: u8,
    pub from: Owner,
    pub to: Owner,
    pub cause: CaptureCause,
}
