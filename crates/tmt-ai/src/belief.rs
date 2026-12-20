// SPDX-License-Identifier: GPL-3.0-only

use tmt_core::{
    Arrows, BotView, CardCatalog, CardInstance, CardType, HAND_SIZE, MatchPhase, Mulberry32,
    VisibleCard, VisibleCell, VisibleStat,
};

use crate::fast_board::{Cell, FastBoard, Phase, Unit};

/// PS1 FF9 original arrow-count probability weights (sum = 100) for `0..=8` arrows.
pub const PS1_ARROW_COUNT_WEIGHTS: [u32; 9] = [1, 8, 25, 31, 18, 9, 5, 2, 1];

/// Sample an arrow count in `0..=8` following the PS1 FF9 weights.
pub fn sample_ps1_arrow_count(rng: &mut Mulberry32) -> u32 {
    let roll = rng.next_u32_bound(100);
    let mut acc = 0u32;
    for (count, &weight) in PS1_ARROW_COUNT_WEIGHTS.iter().enumerate() {
        acc += weight;
        if roll < acc {
            return count as u32;
        }
    }
    8
}

/// Sample an 8-direction arrow mask using PS1 FF9 arrow-count weights.
pub fn sample_ps1_arrows(rng: &mut Mulberry32) -> Arrows {
    let count = sample_ps1_arrow_count(rng);
    let mut arrows = 0u8;
    while arrows.count_ones() < count {
        arrows |= 1 << (rng.next_u32() & 7);
    }
    Arrows(arrows)
}

#[inline]
fn roll_ps1_stat(max: u8, rng: &mut Mulberry32) -> u8 {
    let half = max >> 1;
    if half == 0 {
        0
    } else {
        half + rng.next_u32_bound(u32::from(half)) as u8
    }
}

/// Built-in PS1 FF9 100-card stat ceilings `(id, base_type, tier, max_atk, max_pdef, max_mdef)`
/// used when no external `CardCatalog` is provided.
const PS1_FALLBACK_SPECIES: [(u8, CardType, u8, u8, u8, u8); 100] = [
    (0, CardType::P, 1, 7, 9, 4),
    (1, CardType::P, 1, 9, 10, 4),
    (2, CardType::P, 1, 11, 12, 10),
    (3, CardType::M, 1, 13, 6, 19),
    (4, CardType::P, 1, 15, 13, 13),
    (5, CardType::P, 1, 17, 15, 8),
    (6, CardType::P, 1, 19, 19, 11),
    (7, CardType::M, 1, 21, 12, 21),
    (8, CardType::P, 1, 23, 23, 13),
    (9, CardType::P, 1, 25, 18, 4),
    (10, CardType::M, 2, 27, 6, 26),
    (11, CardType::M, 2, 29, 20, 27),
    (12, CardType::M, 2, 31, 9, 33),
    (13, CardType::M, 2, 33, 15, 39),
    (14, CardType::P, 2, 35, 36, 8),
    (15, CardType::P, 2, 37, 37, 17),
    (16, CardType::M, 2, 39, 12, 38),
    (17, CardType::P, 2, 41, 38, 16),
    (18, CardType::P, 2, 43, 11, 34),
    (19, CardType::P, 2, 45, 40, 19),
    (20, CardType::M, 3, 47, 29, 25),
    (21, CardType::P, 3, 49, 45, 4),
    (22, CardType::P, 3, 51, 48, 27),
    (23, CardType::P, 3, 53, 195, 4),
    (24, CardType::M, 3, 55, 33, 29),
    (25, CardType::M, 3, 57, 34, 30),
    (26, CardType::M, 3, 59, 22, 40),
    (27, CardType::P, 3, 61, 68, 12),
    (28, CardType::P, 3, 63, 37, 18),
    (29, CardType::P, 3, 65, 62, 34),
    (30, CardType::P, 4, 67, 91, 18),
    (31, CardType::P, 4, 69, 59, 58),
    (32, CardType::M, 4, 71, 32, 96),
    (33, CardType::P, 4, 73, 64, 8),
    (34, CardType::M, 4, 75, 43, 39),
    (35, CardType::P, 4, 77, 65, 71),
    (36, CardType::M, 4, 79, 45, 41),
    (37, CardType::M, 4, 81, 10, 70),
    (38, CardType::P, 4, 83, 80, 29),
    (39, CardType::M, 4, 85, 36, 75),
    (40, CardType::M, 5, 87, 50, 50),
    (41, CardType::M, 5, 89, 80, 17),
    (42, CardType::M, 5, 91, 51, 47),
    (43, CardType::M, 5, 93, 52, 48),
    (44, CardType::M, 5, 84, 37, 54),
    (45, CardType::P, 5, 41, 54, 50),
    (46, CardType::M, 5, 90, 30, 145),
    (47, CardType::M, 5, 98, 72, 29),
    (48, CardType::M, 5, 86, 57, 99),
    (49, CardType::M, 5, 102, 250, 8),
    (50, CardType::M, 6, 125, 105, 45),
    (51, CardType::P, 6, 189, 71, 106),
    (52, CardType::P, 6, 197, 110, 12),
    (53, CardType::P, 6, 236, 125, 194),
    (54, CardType::P, 6, 221, 6, 199),
    (55, CardType::M, 6, 250, 200, 20),
    (56, CardType::M, 6, 134, 40, 63),
    (57, CardType::M, 6, 190, 162, 2),
    (58, CardType::M, 6, 208, 17, 17),
    (59, CardType::M, 6, 83, 6, 95),
    (60, CardType::M, 7, 100, 150, 17),
    (61, CardType::M, 7, 74, 29, 103),
    (62, CardType::M, 7, 66, 100, 100),
    (63, CardType::M, 7, 205, 136, 72),
    (64, CardType::M, 7, 183, 100, 22),
    (65, CardType::M, 7, 200, 145, 83),
    (66, CardType::M, 7, 226, 96, 90),
    (67, CardType::M, 7, 139, 36, 22),
    (68, CardType::M, 7, 162, 22, 100),
    (69, CardType::M, 7, 225, 183, 86),
    (70, CardType::P, 8, 255, 180, 6),
    (71, CardType::P, 8, 248, 24, 102),
    (72, CardType::P, 8, 202, 180, 56),
    (73, CardType::M, 8, 100, 100, 100),
    (74, CardType::M, 8, 199, 56, 195),
    (75, CardType::M, 8, 12, 200, 255),
    (76, CardType::P, 8, 12, 5, 19),
    (77, CardType::P, 8, 112, 60, 10),
    (78, CardType::P, 8, 10, 105, 175),
    (79, CardType::P, 8, 32, 4, 6),
    (80, CardType::P, 9, 143, 144, 20),
    (81, CardType::P, 9, 98, 62, 16),
    (82, CardType::M, 9, 185, 145, 201),
    (83, CardType::P, 9, 45, 100, 10),
    (84, CardType::P, 9, 99, 75, 2),
    (85, CardType::P, 9, 143, 20, 144),
    (86, CardType::P, 9, 33, 106, 19),
    (87, CardType::P, 9, 228, 145, 32),
    (88, CardType::P, 9, 3, 5, 12),
    (89, CardType::P, 9, 25, 30, 30),
    (90, CardType::M, 10, 3, 5, 12),
    (91, CardType::P, 10, 2, 2, 2),
    (92, CardType::P, 10, 40, 33, 6),
    (93, CardType::P, 10, 4, 178, 100),
    (94, CardType::P, 10, 6, 100, 178),
    (95, CardType::M, 10, 113, 88, 88),
    (96, CardType::P, 10, 46, 17, 56),
    (97, CardType::M, 10, 127, 127, 127),
    (98, CardType::P, 10, 128, 127, 127),
    (99, CardType::P, 10, 129, 127, 127),
];

fn range(stat: VisibleStat) -> impl Iterator<Item = u8> {
    let low = stat.high_nibble << 4;
    (low..=(low | 15)).filter(move |&raw| {
        stat.revealed.is_none_or(|known| raw == known)
            && stat.battle_value.is_none_or(|known| raw.max(1) == known)
    })
}

/// Uniform low-nibble prior conditioned on every visible battle observation.
pub(crate) fn stat_support(card: VisibleCard) -> Vec<CardInstance> {
    let mut support = Vec::new();
    for atk in range(card.atk) {
        for pdef in range(card.pdef) {
            for mdef in range(card.mdef) {
                let possible = card
                    .min_defense
                    .is_none_or(|known| pdef.min(mdef).max(1) == known)
                    && card
                        .min_stat
                        .is_none_or(|known| atk.min(pdef).min(mdef).max(1) == known)
                    && card
                        .max_stat
                        .is_none_or(|known| atk.max(pdef).max(mdef).max(1) == known);
                if possible {
                    support.push(CardInstance {
                        species_id: card.species_id,
                        arrows: card.arrows,
                        card_type: card.card_type,
                        atk,
                        pdef,
                        mdef,
                    });
                }
            }
        }
    }
    support
}

pub(crate) struct Belief<'a> {
    view: &'a BotView,
    catalog: Option<&'a CardCatalog>,
    support: [Vec<CardInstance>; 16],
}

impl<'a> Belief<'a> {
    #[cfg(test)]
    pub fn new(view: &'a BotView) -> Self {
        Self::with_catalog(view, None)
    }

    pub fn with_catalog(view: &'a BotView, catalog: Option<&'a CardCatalog>) -> Self {
        let support = std::array::from_fn(|pos| match view.board[pos] {
            VisibleCell::Occupied(placed) => stat_support(placed.card),
            _ => Vec::new(),
        });
        Self {
            view,
            catalog,
            support,
        }
    }

    pub fn sample(&self, rng: &mut Mulberry32) -> FastBoard {
        let view = self.view;
        let opponent = view.side.flip();
        let mut observed = [None; HAND_SIZE];
        let mut observed_len = 0usize;
        let mut used_slots = [false; HAND_SIZE];
        let cells = std::array::from_fn(|pos| match view.board[pos] {
            VisibleCell::Empty => Cell::Empty,
            VisibleCell::Blocked => Cell::Blocked,
            VisibleCell::Occupied(placed) => {
                let support = &self.support[pos];
                let card = support[rng.next_u32_bound(support.len() as u32) as usize];
                if placed.origin.owner == opponent {
                    used_slots[placed.origin.hand_slot as usize] = true;
                    if observed_len < HAND_SIZE {
                        observed[observed_len] = Some(card);
                        observed_len += 1;
                    }
                }
                Cell::Occupied(Unit {
                    card,
                    owner: placed.owner,
                    origin: placed.origin.owner,
                })
            }
        });
        let mut hands = [[None; HAND_SIZE]; 2];
        hands[view.side.index()] = view.my_hand;
        let available = used_slots.iter().filter(|&&used| !used).count();
        assert_eq!(available, view.opp_hand_count as usize);
        for (slot, &used) in used_slots.iter().enumerate() {
            if !used {
                hands[opponent.index()][slot] = Some(sample_hidden_card(
                    &observed[..observed_len],
                    self.catalog,
                    rng,
                ));
            }
        }
        let phase = match view.phase {
            MatchPhase::PlaceCard => Phase::Place,
            MatchPhase::SelectBattleTarget { attacker_pos, .. } => Phase::Select(attacker_pos),
            MatchPhase::Finished(_) => Phase::Finished,
        };
        FastBoard {
            cells,
            hands,
            turn: view.turn,
            phase,
            move_index: view.move_index,
        }
    }
}

/// Posterior predictive prior grounded in the PS1 FF9 100-card pool (or a
/// supplied `CardCatalog`) and exact PS1 arrow-count weights `[1,8,25,31,18,9,5,2,1]`.
/// When opponent cards have already been observed on the board, draws are
/// biased toward the observed tier neighborhood (`±1` tier) while preserving
/// diffuse prior mass across the full catalog.
fn sample_hidden_card(
    observed: &[Option<CardInstance>],
    catalog: Option<&CardCatalog>,
    rng: &mut Mulberry32,
) -> CardInstance {
    let pick = rng.next_u32_bound(observed.len() as u32 + 2) as usize;
    let anchor_species = observed.get(pick).and_then(|c| *c).map(|c| c.species_id);

    if let Some(cat) = catalog.filter(|c| !c.cards.is_empty()) {
        if let Some(species_id) = anchor_species
            && let Some(anchor) = cat.get(species_id)
        {
            let target_tier = anchor.tier;
            let count = cat
                .cards
                .iter()
                .filter(|s| s.tier.abs_diff(target_tier) <= 1)
                .count();
            if count > 0 {
                let mut idx = rng.next_u32_bound(count as u32) as usize;
                for species in &cat.cards {
                    if species.tier.abs_diff(target_tier) <= 1 {
                        if idx == 0 {
                            return species.roll_instance(rng);
                        }
                        idx -= 1;
                    }
                }
            }
        }
        let species = &cat.cards[rng.next_u32_bound(cat.cards.len() as u32) as usize];
        return species.roll_instance(rng);
    }

    let (species_id, base_type, _, max_atk, max_pdef, max_mdef) = if let Some(anchor_id) =
        anchor_species
        && let Some(&(_, _, target_tier, _, _, _)) = PS1_FALLBACK_SPECIES.get(anchor_id as usize)
    {
        let count = PS1_FALLBACK_SPECIES
            .iter()
            .filter(|s| s.2.abs_diff(target_tier) <= 1)
            .count();
        let mut idx = rng.next_u32_bound(count as u32) as usize;
        let mut chosen = PS1_FALLBACK_SPECIES[anchor_id as usize];
        for &entry in &PS1_FALLBACK_SPECIES {
            if entry.2.abs_diff(target_tier) <= 1 {
                if idx == 0 {
                    chosen = entry;
                    break;
                }
                idx -= 1;
            }
        }
        chosen
    } else {
        PS1_FALLBACK_SPECIES[rng.next_u32_bound(PS1_FALLBACK_SPECIES.len() as u32) as usize]
    };

    let card_type = if rng.next_u32() & 0x7F == 0 {
        CardType::X
    } else {
        base_type
    };
    CardInstance {
        species_id,
        card_type,
        arrows: sample_ps1_arrows(rng),
        atk: roll_ps1_stat(max_atk, rng),
        pdef: roll_ps1_stat(max_pdef, rng),
        mdef: roll_ps1_stat(max_mdef, rng),
    }
}

pub(crate) fn seeded_rng(seed: u64) -> Mulberry32 {
    let mixed = crate::tt::mix(seed);
    Mulberry32::new(mixed as u32)
}

/// Lower-tail conditional value at risk, with fractional boundary mass.
pub fn lower_cvar(samples: &[f64], tail: f64) -> f64 {
    assert!(!samples.is_empty() && tail > 0.0 && tail <= 1.0);
    let mut sorted = samples.to_vec();
    sorted.sort_by(f64::total_cmp);
    let mass = sorted.len() as f64 * tail;
    let whole = mass.floor() as usize;
    let sum: f64 = sorted[..whole].iter().sum();
    let remainder = mass - whole as f64;
    let boundary = if remainder > 0.0 {
        sorted[whole] * remainder
    } else {
        0.0
    };
    (sum + boundary) / mass
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_and_one_are_indistinguishable_in_battle() {
        let stat = VisibleStat {
            high_nibble: 0,
            battle_value: Some(1),
            revealed: None,
        };
        let support = stat_support(VisibleCard {
            species_id: 0,
            arrows: Arrows(0),
            card_type: CardType::A,
            atk: stat,
            pdef: stat,
            mdef: stat,
            min_defense: Some(1),
            min_stat: Some(1),
            max_stat: Some(1),
        });
        assert_eq!(support.len(), 8);
        assert!(support.iter().all(|card| card.max_stat() <= 1));
    }

    #[test]
    fn cvar_integrates_fractional_mass() {
        assert_eq!(lower_cvar(&[0.0, 10.0, 20.0], 0.5), 10.0 / 3.0);
    }

    #[test]
    fn same_public_view_produces_the_same_posterior_world() {
        use crate::fixtures::card;
        use tmt_core::{MatchState, MoveAction, Owner};

        let mut hands = [[card(0, 0, 0); 5]; 2];
        let mut first = MatchState::with_layout(5, hands, &[], Owner::Player).unwrap();
        hands[1][0] = card(15, 15, 0);
        hands[1][1] = card(255, 255, 255);
        let mut second = MatchState::with_layout(6, hands, &[], Owner::Player).unwrap();
        for state in [&mut first, &mut second] {
            state
                .apply_action(MoveAction::PlaceCard {
                    hand_slot: 0,
                    pos: 0,
                })
                .unwrap();
            state
                .apply_action(MoveAction::PlaceCard {
                    hand_slot: 0,
                    pos: 1,
                })
                .unwrap();
        }
        let first = first.bot_view(Owner::Player);
        let second = second.bot_view(Owner::Player);
        assert_eq!(first, second);
        assert_eq!(
            Belief::new(&first).sample(&mut seeded_rng(8)),
            Belief::new(&second).sample(&mut seeded_rng(8))
        );
    }

    #[test]
    fn ps1_arrow_count_weights_match_expected_distribution() {
        assert_eq!(PS1_ARROW_COUNT_WEIGHTS.iter().sum::<u32>(), 100);
        let mut rng = seeded_rng(12345);
        let mut counts = [0u32; 9];
        let trials = 20_000;
        for _ in 0..trials {
            let c = sample_ps1_arrow_count(&mut rng) as usize;
            counts[c] += 1;
        }
        // Peak must be at 3 arrows (31%), followed by 2 arrows (25%), and 0/8 arrows are rare (~1%).
        assert!(counts[3] > counts[2]);
        assert!(counts[2] > counts[4]);
        assert!(counts[0] < counts[2] / 5);
        assert!(counts[8] < counts[2] / 5);
    }

    #[test]
    fn catalog_belief_samples_from_supplied_species() {
        use crate::fixtures::card;
        use tmt_core::{CardSpecies, MatchState, Owner};

        let catalog = CardCatalog {
            schema_version: 1,
            stat_provenance: None,
            cards: vec![CardSpecies {
                id: 77,
                slug: "test-card".into(),
                tier: 5,
                rarity: 3,
                default_atk: 100,
                max_atk: 112,
                default_pdef: 50,
                max_pdef: 60,
                default_mdef: 10,
                max_mdef: 10,
                base_type: CardType::P,
                sprite_key: "test".into(),
            }],
        };
        let state =
            MatchState::with_layout(3, [[card(0, 0, 0); 5]; 2], &[], Owner::Player).unwrap();
        let view = state.bot_view(Owner::Player);
        let board = Belief::with_catalog(&view, Some(&catalog)).sample(&mut seeded_rng(99));
        for slot in board.hands[Owner::Opponent.index()].iter().flatten() {
            assert_eq!(slot.species_id, 77);
            assert!(slot.atk >= 56 && slot.atk < 112);
            assert!(slot.pdef >= 30 && slot.pdef < 60);
            assert!(slot.mdef >= 5 && slot.mdef < 10);
        }
    }
}
