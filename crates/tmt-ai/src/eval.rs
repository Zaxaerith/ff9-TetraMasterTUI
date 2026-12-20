// SPDX-License-Identifier: GPL-3.0-only

use tmt_core::{CardInstance, CardType, Direction, Owner, effective_stats};

use crate::fast_board::{Cell, FastBoard, Phase, promotion};

/// Exact PS1 remainder-roll probability, with ties awarded to the defender.
pub fn battle_win_probability(atk_stat: u8, def_stat: u8) -> f64 {
    let a = f64::from(atk_stat.max(1));
    let d = f64::from(def_stat.max(1));
    if a <= d {
        (a - 1.0) / (2.0 * d)
    } else {
        1.0 - (d + 1.0) / (2.0 * a)
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Value {
    pub cp: f64,
    pub win: f64,
}

impl Value {
    pub fn accumulate(&mut self, probability: f64, other: Self) {
        self.cp += probability * other.cp;
        self.win += probability * other.win;
    }
}

const CARD_CP: f64 = 100.0;
const FLIP_CP: f64 = 2.0 * CARD_CP;
const PROMOTION_CP: f64 = 8.0;

fn type_value(card: CardInstance) -> f64 {
    match card.card_type {
        CardType::P | CardType::M => 0.0,
        CardType::X => PROMOTION_CP,
        CardType::A => 2.0 * PROMOTION_CP,
    }
}

fn sign(owner: Owner, side: Owner) -> f64 {
    if owner == side { 1.0 } else { -1.0 }
}

/// An open side is a potential free capture; an off-board or blocked arrow
/// cannot be used to contest an incoming attack.
fn exposure(board: &FastBoard, pos: u8, card: CardInstance) -> f64 {
    let mut penalty = 0.0;
    for dir in Direction::ALL {
        match dir.neighbor(pos).map(|p| board.cells[p as usize]) {
            Some(Cell::Empty) if !card.arrows.contains(dir) => penalty += 3.0,
            Some(Cell::Blocked) | None if card.arrows.contains(dir) => penalty += 0.75,
            _ => {}
        }
    }
    penalty
}

/// Bitmask of board positions (bits `0..16`) pointed to by `arrows` from `pos`.
#[inline]
fn arrow_target_mask(pos: u8, arrows: u8) -> u16 {
    let mut mask = 0u16;
    let mut bits = arrows;
    while bits != 0 {
        let idx = bits.trailing_zeros() as usize;
        bits &= bits - 1;
        if let Some(target) = Direction::ALL[idx].neighbor(pos) {
            mask |= 1u16 << target;
        }
    }
    mask
}

/// The best immediate capture opportunity still available to a hand.
/// Contested captures count the loser's entire one-hop combo on each side.
/// Uses stack arrays and bitmasks with zero heap allocations.
fn threat(board: &FastBoard, side: Owner) -> f64 {
    let mut best: f64 = 0.0;
    for (pos, cell) in board.cells.iter().enumerate() {
        if *cell != Cell::Empty {
            continue;
        }
        let pos = pos as u8;
        let mut opp_dir_mask = 0u8;
        let mut opp_back_arrow_mask = 0u8;
        let mut opp_pos = [0u8; 8];
        for (d, dir) in Direction::ALL.into_iter().enumerate() {
            if let Some(neighbor) = dir.neighbor(pos)
                && let Some(unit) = board.cells[neighbor as usize].unit()
                && unit.owner != side
            {
                let bit = 1u8 << d;
                opp_dir_mask |= bit;
                opp_pos[d] = neighbor;
                if unit.card.arrows.contains(dir.opposite()) {
                    opp_back_arrow_mask |= bit;
                }
            }
        }
        if opp_dir_mask == 0 {
            continue;
        }
        for card in board.hands[side.index()].iter().flatten() {
            let hit_dirs = card.arrows.0 & opp_dir_mask;
            if hit_dirs == 0 {
                continue;
            }
            let contested_dirs = hit_dirs & opp_back_arrow_mask;
            let simple_dirs = hit_dirs & !opp_back_arrow_mask;
            if contested_dirs == 0 {
                best = best.max(f64::from(simple_dirs.count_ones()) * FLIP_CP);
                continue;
            }
            let mut simple_pos_mask = 0u16;
            let mut sbits = simple_dirs;
            while sbits != 0 {
                let d = sbits.trailing_zeros() as usize;
                sbits &= sbits - 1;
                simple_pos_mask |= 1u16 << opp_pos[d];
            }
            let mut contested_pos_mask = 0u16;
            let mut cbits = contested_dirs;
            while cbits != 0 {
                let d = cbits.trailing_zeros() as usize;
                cbits &= cbits - 1;
                contested_pos_mask |= 1u16 << opp_pos[d];
            }

            let loss = FLIP_CP * (1.0 + f64::from(board.combo_count(pos, *card, side)));
            let promote = promotion(card.card_type).map_or(0.0, |(_, rate)| rate);

            let mut iter_bits = contested_dirs;
            while iter_bits != 0 {
                let d = iter_bits.trailing_zeros() as usize;
                iter_bits &= iter_bits - 1;
                let neighbor = opp_pos[d];
                let defender = board.unit(neighbor);
                let (a, def_stat) = effective_stats(*card, defender.card);
                let p = battle_win_probability(a, def_stat);
                let combo_mask = arrow_target_mask(neighbor, defender.card.arrows.0);
                let gain = FLIP_CP
                    * (1.0 + f64::from(board.combo_count(neighbor, defender.card, defender.owner)));
                let counter_promote =
                    promotion(defender.card.card_type).map_or(0.0, |(_, rate)| rate);
                let remaining_contested = contested_pos_mask & !(1u16 << neighbor) & !combo_mask;
                let simple_gain = if remaining_contested == 0 {
                    FLIP_CP * f64::from((simple_pos_mask & !combo_mask).count_ones())
                } else {
                    0.0
                };
                let expected = p * (gain + simple_gain + promote * PROMOTION_CP)
                    + (1.0 - p)
                        * (-loss + sign(defender.origin, side) * counter_promote * PROMOTION_CP);
                best = best.max(expected);
            }
        }
    }
    best
}

pub(crate) fn position(board: &FastBoard, side: Owner) -> Value {
    let mut material = 0.0;
    let mut growth = 0.0;
    let mut safety = 0.0;
    for (pos, cell) in board.cells.iter().enumerate() {
        if let Some(unit) = cell.unit() {
            material += sign(unit.owner, side) * CARD_CP;
            growth += sign(unit.origin, side) * type_value(unit.card);
            safety -= sign(unit.owner, side) * exposure(board, pos as u8, unit.card);
        }
    }
    if board.phase == Phase::Finished {
        return Value {
            cp: material + growth,
            win: f64::from(u8::from(material > 0.0)),
        };
    }

    // Each remaining hand card will contribute one placement before the end.
    for owner in Owner::ALL {
        for &card in board.hands[owner.index()].iter().flatten() {
            material += sign(owner, side) * CARD_CP;
            growth += sign(owner, side) * type_value(card);
        }
    }
    let potential = 0.22 * (threat(board, side) - threat(board, side.flip()));
    let cp = material + growth + safety + potential;
    let remaining = f64::from(10 - board.move_index).max(1.0);
    // Heuristic probability at the search horizon; terminal branches are exact.
    let win = 1.0 / (1.0 + (-cp / (75.0 * remaining.sqrt())).exp());
    Value { cp, win }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probability_matches_every_remainder_pair() {
        for a in [0u8, 1, 2, 15, 127, 255] {
            for d in [0u8, 1, 2, 16, 128, 255] {
                let wins = (0..a.max(1))
                    .flat_map(|atk| (0..d.max(1)).map(move |def| atk > def))
                    .filter(|&win| win)
                    .count();
                let exact = wins as f64 / (f64::from(a.max(1)) * f64::from(d.max(1)));
                assert!((battle_win_probability(a, d) - exact).abs() < 1e-12);
            }
        }
        assert_eq!(battle_win_probability(0, 0), 0.0);
        assert_eq!(battle_win_probability(1, 255), 0.0);
        assert!((battle_win_probability(255, 1) - 254.0 / 255.0).abs() < 1e-12);
    }
}
