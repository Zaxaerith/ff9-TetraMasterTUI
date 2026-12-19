// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeMap;

use serde::Deserialize;
use tmt_core::career::{grow_card, upgrade_card_type};
use tmt_core::{
    Arrows, BattleEvent, CardCatalog, CardInstance, CardSpecies, CardType, CareerError, Cell,
    CollectorLevel, Direction, HAND_SIZE, I18nCatalog, Inventory, MatchError, MatchEvent,
    MatchOutcome, MatchPhase, MatchSettlement, MatchState, MoveAction, Mulberry32, Owner, TMPos,
    VisibleCell, WorldCatalog, blocked_count, collector_level, roll_battle,
};

const PROBES: &str = include_str!("../../../tests/differential/probes_rules.json");
const FIXTURES: &str = include_str!("../../../tests/differential/fixtures_ps1.json");
const MATCHES: &str = include_str!("../../../tests/differential/matches_deterministic.json");

#[derive(Deserialize)]
struct ProbeFile {
    schema_version: u8,
    battles: Vec<BattleProbe>,
    growth_seeds: BTreeMap<u8, u32>,
    upgrade_seeds: BTreeMap<u8, u32>,
    blocks: BlockProbe,
    growth: GrowthProbe,
    collector: CollectorProbe,
}

#[derive(Deserialize)]
struct BlockProbe {
    count_weights: [u8; 7],
}

#[derive(Deserialize)]
struct GrowthProbe {
    defender_promotion_seed: u32,
}

#[derive(Deserialize)]
struct CollectorProbe {
    rank_thresholds: Vec<u16>,
    rank_titles: Vec<String>,
    ps1_1700_text_index: u8,
}

#[derive(Deserialize)]
struct BattleProbe {
    id: String,
    seed: u32,
    kind: CardType,
    a: [u8; 3],
    d: [u8; 3],
    expected: BattleEvent,
}

#[derive(Deserialize)]
struct FixtureFile {
    schema_version: u8,
    cases: Vec<Fixture>,
}

#[derive(Deserialize)]
struct Fixture {
    id: String,
    seed: u32,
    first: Owner,
    blocked: Vec<u8>,
    hands: [[CardInstance; HAND_SIZE]; 2],
    actions: Vec<MoveAction>,
    expected: ExpectedPosition,
}

#[derive(Deserialize)]
struct ExpectedPosition {
    phase: MatchPhase,
    turn: Owner,
    move_index: u8,
    score: [u8; 2],
    owners: Vec<(u8, Owner)>,
    last_events: Vec<MatchEvent>,
}

#[derive(Deserialize)]
struct MatchFile {
    schema_version: u8,
    setup_seeds: Vec<SetupProbe>,
    matches: Vec<CompleteMatch>,
}

#[derive(Deserialize)]
struct SetupProbe {
    seed: u32,
    raw: [u32; 4],
    blocked: Vec<u8>,
    first: Owner,
}

#[derive(Deserialize)]
struct CompleteMatch {
    id: String,
    seed: u32,
    first: Owner,
    blocked: Vec<u8>,
    hands: [[CardInstance; HAND_SIZE]; 2],
    actions: Vec<MoveAction>,
    score: [u8; 2],
    expected: MatchOutcome,
    prize_selection: Option<u8>,
    prizes: Vec<u8>,
}

fn probes() -> ProbeFile {
    serde_json::from_str(PROBES).unwrap()
}

fn fixtures() -> FixtureFile {
    serde_json::from_str(FIXTURES).unwrap()
}

fn matches() -> MatchFile {
    serde_json::from_str(MATCHES).unwrap()
}

fn card(id: u8, arrows: u8, stats: [u8; 3], card_type: CardType) -> CardInstance {
    CardInstance {
        species_id: id,
        arrows: Arrows(arrows),
        atk: stats[0],
        pdef: stats[1],
        mdef: stats[2],
        card_type,
    }
}

fn species(id: u8, max: u8) -> CardSpecies {
    CardSpecies {
        id,
        slug: format!("fixture_{id}"),
        tier: id / 10 + 1,
        default_atk: 0,
        max_atk: max,
        default_pdef: 0,
        max_pdef: max,
        default_mdef: 0,
        max_mdef: max,
        base_type: CardType::P,
        sprite_key: format!("cards/fixture_{id}.px"),
    }
}

fn run_actions(state: &mut MatchState, actions: &[MoveAction]) -> Vec<MatchEvent> {
    let mut last_events = Vec::new();
    for &action in actions {
        assert!(state.legal_moves().contains(&action));
        assert!(state.bot_view(state.turn()).legal_moves().contains(&action));
        last_events = state.apply_action(action).unwrap();
    }
    last_events
}

fn play_complete(fixture: &CompleteMatch) -> MatchState {
    let mut state =
        MatchState::with_layout(fixture.seed, fixture.hands, &fixture.blocked, fixture.first)
            .unwrap();
    run_actions(&mut state, &fixture.actions);
    state
}

#[test]
fn battle_rolls_match_reference_probes() {
    let file = probes();
    assert_eq!(file.schema_version, 1);
    for probe in file.battles {
        let mut rng = Mulberry32::new(probe.seed);
        let actual = roll_battle(
            &mut rng,
            5,
            6,
            card(0, 4, probe.a, probe.kind),
            card(1, 64, probe.d, CardType::P),
        );
        assert_eq!(actual, probe.expected, "{}", probe.id);
        assert_eq!(
            rng.state(),
            probe.seed.wrapping_add(0x6D2B_79F5u32.wrapping_mul(2)),
            "{}",
            probe.id
        );
    }
}

#[test]
fn mulberry_and_random_setup_match_vectors() {
    let file = matches();
    assert_eq!(file.schema_version, 1);
    for probe in file.setup_seeds {
        let mut rng = Mulberry32::new(probe.seed);
        let raw: [u32; 4] = std::array::from_fn(|_| rng.next_u32());
        assert_eq!(raw, probe.raw);
        let hands = [[card(0, 0, [0; 3], CardType::P); HAND_SIZE]; 2];
        let state = MatchState::new(probe.seed, hands);
        let blocked: Vec<_> = state
            .board()
            .iter()
            .enumerate()
            .filter_map(|(pos, cell)| (*cell == Cell::Blocked).then_some(pos as u8))
            .collect();
        assert_eq!(blocked, probe.blocked);
        assert_eq!(state.turn(), probe.first);
        assert_eq!(state.score(), [0, 0]);
    }
}

#[test]
fn block_count_distribution_matches_all_one_hundred_rolls() {
    let mut weights = [0; 7];
    for roll in 0..100 {
        weights[blocked_count(roll)] += 1;
    }
    assert_eq!(weights, probes().blocks.count_weights);
}

#[test]
fn directional_arrows_and_high_nibbles() {
    let arrows = Arrows(0b1000_0011);
    assert_eq!(
        arrows.directions().collect::<Vec<_>>(),
        [Direction::N, Direction::NE, Direction::NW]
    );
    assert_eq!(Arrows(0).directions().count(), 0);
    assert_eq!(Direction::N.neighbor(0), None);
    assert_eq!(Direction::W.neighbor(4), None);
    assert_eq!(Direction::NE.neighbor(7), None);
    assert_eq!(Direction::SW.neighbor(12), None);
    assert_eq!(Direction::SE.neighbor(5), Some(10));
    for direction in Direction::ALL {
        assert_eq!(direction.opposite().opposite(), direction);
    }
    assert_eq!(
        card(0, 0, [15, 16, 255], CardType::M).display_code(),
        "0M1F"
    );
}

#[test]
fn placement_order_and_capture_events_match_fixtures() {
    let file = fixtures();
    assert_eq!(file.schema_version, 1);
    for fixture in file.cases {
        let mut state =
            MatchState::with_layout(fixture.seed, fixture.hands, &fixture.blocked, fixture.first)
                .unwrap();
        let events = run_actions(&mut state, &fixture.actions);
        let owners: Vec<_> = state
            .board()
            .iter()
            .enumerate()
            .filter_map(|(pos, cell)| cell.occupied().map(|card| (pos as u8, card.owner)))
            .collect();
        assert_eq!(state.phase(), &fixture.expected.phase, "{}", fixture.id);
        assert_eq!(state.turn(), fixture.expected.turn, "{}", fixture.id);
        assert_eq!(
            state.move_index(),
            fixture.expected.move_index,
            "{}",
            fixture.id
        );
        assert_eq!(state.score(), fixture.expected.score, "{}", fixture.id);
        assert_eq!(owners, fixture.expected.owners, "{}", fixture.id);
        assert_eq!(events, fixture.expected.last_events, "{}", fixture.id);
        assert_eq!(
            state.bot_view(state.turn()).score(),
            state.score(),
            "{}",
            fixture.id,
        );
    }
}

#[test]
fn opponent_resolves_multiple_targets_in_last_arrow_order() {
    let fixture = fixtures()
        .cases
        .into_iter()
        .find(|fixture| fixture.id == "reverse_order_keeps_second_battle")
        .unwrap();
    let mut state = MatchState::with_layout(
        fixture.seed,
        [fixture.hands[1], fixture.hands[0]],
        &fixture.blocked,
        Owner::Player,
    )
    .unwrap();
    let events = run_actions(&mut state, &fixture.actions[..6]);
    let defenders: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            MatchEvent::Battle(battle) => Some(battle.defender_pos),
            _ => None,
        })
        .collect();
    assert_eq!(defenders, [6, 1]);
    assert_eq!(state.phase(), &MatchPhase::PlaceCard);
    assert_eq!(state.turn(), Owner::Player);
    assert_eq!(state.score(), [0, 6]);
}

#[test]
fn pending_position_round_trips_and_rejects_invalid_actions() {
    let fixture = fixtures()
        .cases
        .into_iter()
        .find(|f| f.id == "multiple_targets_pause")
        .unwrap();
    let mut state =
        MatchState::with_layout(fixture.seed, fixture.hands, &fixture.blocked, fixture.first)
            .unwrap();
    run_actions(&mut state, &fixture.actions);
    let before = state.clone();
    assert_eq!(state.place_card(3, 0), Err(MatchError::WrongPhase));
    assert_eq!(
        state.select_battle_target(9),
        Err(MatchError::InvalidBattleTarget(9))
    );
    assert_eq!(state, before);
    let encoded = TMPos::from_match_state(&state).to_string();
    assert!(!encoded.contains('\n'));
    let mut decoded = encoded
        .parse::<TMPos>()
        .unwrap()
        .into_match_state()
        .unwrap();
    assert_eq!(decoded, state);
    assert_eq!(
        decoded.select_battle_target(6),
        state.select_battle_target(6)
    );
    assert_eq!(decoded, state);
}

#[test]
fn finished_matches_cover_draw_prizes_and_perfect() {
    for fixture in matches().matches {
        let mut state = play_complete(&fixture);
        assert_eq!(
            state.phase(),
            &MatchPhase::Finished(fixture.expected.clone()),
            "{}",
            fixture.id
        );
        assert_eq!(state.score(), fixture.score, "{}", fixture.id);
        assert!(state.legal_moves().is_empty());
        let prize_ids: Vec<_> = state
            .prizes(fixture.prize_selection)
            .unwrap()
            .into_iter()
            .map(|placed| placed.card.species_id)
            .collect();
        assert_eq!(prize_ids, fixture.prizes);
        match fixture.expected {
            MatchOutcome::DrawRematch => {
                let mut twin = state.clone();
                state.rematch().unwrap();
                twin.rematch().unwrap();
                assert_eq!(state, twin);
                assert_eq!(state.phase(), &MatchPhase::PlaceCard);
                assert_eq!(state.move_index(), 0);
                for owner in Owner::ALL {
                    assert_eq!(state.original_hand(owner), fixture.hands[owner.index()]);
                }
            }
            MatchOutcome::PrizePick { .. } => {
                assert_eq!(state.prizes(Some(1)), Err(MatchError::InvalidPrize));
                assert_eq!(state.prizes(None), Err(MatchError::InvalidPrize));
            }
            MatchOutcome::PerfectSweep { .. } => {
                assert_eq!(state.prizes(Some(0)), Err(MatchError::InvalidPrize));
            }
        }
    }
}

fn visible_card(view: &tmt_core::BotView, pos: usize) -> tmt_core::VisibleCard {
    let VisibleCell::Occupied(placed) = view.board[pos] else {
        panic!("expected a visible card")
    };
    placed.card
}

#[test]
fn masked_view_hides_rng_hands_and_ambiguous_low_nibbles() {
    let mut hands = [[card(0, 0, [0; 3], CardType::P); HAND_SIZE]; 2];
    hands[0][0] = card(0, 4, [189, 11, 12], CardType::X);
    hands[1][0] = card(1, 64, [8, 19, 23], CardType::P);
    let mut alternative = hands;
    alternative[1][1] = card(99, 255, [255; 3], CardType::A);
    alternative[1][0].mdef = 25;
    let mut state = MatchState::with_layout(42, hands, &[], Owner::Opponent).unwrap();
    let mut other = MatchState::with_layout(42, alternative, &[], Owner::Opponent).unwrap();
    for state in [&mut state, &mut other] {
        state.place_card(0, 6).unwrap();
        let view = state.bot_view(Owner::Player);
        let visible = visible_card(&view, 6);
        assert_eq!(visible.pdef.high_nibble, 1);
        assert_eq!(visible.pdef.revealed, None);
        assert_eq!(visible.mdef.revealed, None);
        state.place_card(0, 5).unwrap();
    }
    let view = state.bot_view(Owner::Player);
    assert_eq!(view, other.bot_view(Owner::Player));
    let visible = visible_card(&view, 6);
    assert_eq!(visible.min_defense, Some(19));
    assert_eq!(visible.pdef.revealed, None);
    assert_eq!(visible.mdef.revealed, None);
    assert_eq!(visible.atk.revealed, None);
    assert_eq!(visible_card(&view, 5).atk.revealed, Some(189));
    assert_eq!(
        visible_card(&state.bot_view(Owner::Opponent), 5)
            .atk
            .revealed,
        Some(189)
    );
    let encoded = view.to_tmpos().to_string();
    assert!(!encoded.contains("\"rng\""));
    let decoded = TMPos::parse(&encoded).unwrap();
    assert_eq!(decoded.to_bot_view(Owner::Player).unwrap(), view);
    assert!(decoded.to_bot_view(Owner::Opponent).is_err());
    assert!(decoded.into_match_state().is_err());
}

#[test]
fn battle_reveals_only_the_relevant_stats() {
    let mut hands = [[card(0, 0, [0; 3], CardType::P); HAND_SIZE]; 2];
    hands[0][0] = card(0, 4, [14, 202, 79], CardType::A);
    hands[1][0] = card(1, 64, [15, 55, 82], CardType::P);
    let mut state = MatchState::with_layout(42, hands, &[], Owner::Opponent).unwrap();
    state.place_card(0, 6).unwrap();
    state.place_card(0, 5).unwrap();
    let defender = visible_card(&state.bot_view(Owner::Player), 6);
    assert_eq!(defender.min_stat, Some(15));
    assert_eq!(defender.atk.revealed, Some(15));
    assert_eq!(defender.pdef.revealed, None);
    assert_eq!(defender.mdef.revealed, None);
    let attacker = visible_card(&state.bot_view(Owner::Opponent), 5);
    assert_eq!(attacker.max_stat, Some(202));
    assert_eq!(attacker.pdef.revealed, Some(202));
    assert_eq!(attacker.atk.revealed, None);
    assert_eq!(attacker.mdef.revealed, None);

    hands[0][0].card_type = CardType::P;
    let mut state = MatchState::with_layout(42, hands, &[], Owner::Opponent).unwrap();
    state.place_card(0, 6).unwrap();
    state.place_card(0, 5).unwrap();
    let defender = visible_card(&state.bot_view(Owner::Player), 6);
    assert_eq!(defender.pdef.revealed, Some(55));
    assert_eq!(defender.atk.revealed, None);
    assert_eq!(defender.mdef.revealed, None);
}

#[test]
fn zero_and_one_battle_starts_remain_indistinguishable() {
    let mut hands = [[card(0, 0, [0; 3], CardType::P); HAND_SIZE]; 2];
    hands[0][0] = card(0, 4, [0; 3], CardType::P);
    hands[1][0] = card(1, 64, [0; 3], CardType::P);
    let mut alternative = hands;
    alternative[1][0].pdef = 1;
    let mut state = MatchState::with_layout(42, hands, &[], Owner::Opponent).unwrap();
    let mut other = MatchState::with_layout(42, alternative, &[], Owner::Opponent).unwrap();
    for state in [&mut state, &mut other] {
        state.place_card(0, 6).unwrap();
        state.place_card(0, 5).unwrap();
    }
    let view = state.bot_view(Owner::Player);
    assert_eq!(view, other.bot_view(Owner::Player));
    let defender = visible_card(&view, 6);
    assert_eq!(defender.pdef.battle_value, Some(1));
    assert_eq!(defender.pdef.revealed, None);
    assert_eq!(defender.pdef.high_nibble, 0);
}

#[test]
fn defender_promotion_survives_draw_rematch() {
    let seed = probes().growth.defender_promotion_seed;
    let mut hands = [[card(0, 0, [0; 3], CardType::P); HAND_SIZE]; 2];
    hands[0][0] = card(0, 4, [0; 3], CardType::P);
    hands[0][1] = card(1, 64, [0; 3], CardType::P);
    hands[1][0] = card(5, 64, [0; 3], CardType::P);
    let mut state = MatchState::with_layout(seed, hands, &[], Owner::Opponent).unwrap();
    state.place_card(0, 6).unwrap();
    let events = state.place_card(0, 5).unwrap();
    assert!(events.contains(&MatchEvent::TypeUpgrade {
        pos: 6,
        from: CardType::P,
        to: CardType::X
    }));
    for (slot, (opponent, player)) in [(0, 1), (2, 3), (8, 9), (12, 13)].into_iter().enumerate() {
        state.place_card(slot as u8 + 1, opponent).unwrap();
        state.place_card(slot as u8 + 1, player).unwrap();
    }
    assert_eq!(
        state.phase(),
        &MatchPhase::Finished(MatchOutcome::DrawRematch)
    );
    assert_eq!(
        state.current_hand(Owner::Opponent)[0].card_type,
        CardType::X
    );
    assert_eq!(state.original_hand(Owner::Opponent), hands[1]);
    state.rematch().unwrap();
    assert_eq!(
        state.current_hand(Owner::Opponent)[0].card_type,
        CardType::X
    );
    assert_eq!(state.original_hand(Owner::Opponent), hands[1]);
    let restored = TMPos::parse(&TMPos::from_match_state(&state).to_string())
        .unwrap()
        .into_match_state()
        .unwrap();
    assert_eq!(restored, state);
}

#[test]
fn post_match_growth_and_upgrade_thresholds() {
    let file = probes();
    let definition = species(0, 255);
    for (stat, seed) in file.growth_seeds {
        let mut instance = card(0, 0, [3, 4, 5], CardType::P);
        grow_card(&mut instance, &definition, &mut Mulberry32::new(seed));
        let mut expected = [3, 4, 5];
        expected[usize::from(stat)] += 1;
        assert_eq!([instance.atk, instance.pdef, instance.mdef], expected);
        let mut capped = card(0, 0, [255; 3], CardType::P);
        grow_card(&mut capped, &definition, &mut Mulberry32::new(seed));
        assert_eq!([capped.atk, capped.pdef, capped.mdef], [255; 3]);
        let mut capped_stat = [3, 4, 5];
        capped_stat[usize::from(stat)] = 255;
        let mut capped = card(0, 0, capped_stat, CardType::P);
        grow_card(&mut capped, &definition, &mut Mulberry32::new(seed));
        assert_eq!([capped.atk, capped.pdef, capped.mdef], capped_stat);
    }
    for (roll, seed) in file.upgrade_seeds {
        for (initial, promoted, mask) in [
            (CardType::P, CardType::X, 0x3F),
            (CardType::M, CardType::X, 0x3F),
            (CardType::X, CardType::A, 0x7F),
        ] {
            let mut instance = card(0, 0, [0; 3], initial);
            upgrade_card_type(&mut instance, &mut Mulberry32::new(seed));
            assert_eq!(
                instance.card_type,
                if roll & mask == 0 { promoted } else { initial }
            );
        }
    }
}

#[test]
fn collector_and_inventory_hard_cap() {
    let mut cards: Vec<_> = (0..100)
        .map(|id| card(id, id, [0; 3], CardType::A))
        .collect();
    let level = collector_level(&cards);
    assert_eq!(
        (level.points, level.rank_number, level.rank),
        (1700, 32, "The Collector")
    );
    cards[0].card_type = CardType::P;
    let level = collector_level(&cards);
    assert_eq!((level.points, level.rank), (1698, "Master"));
    cards[1].card_type = CardType::X;
    assert_eq!(collector_level(&cards).rank, "Pro");
    assert_eq!(collector_level(&[cards[0], cards[0]]).points, 15);
    assert_eq!(collector_level(&[]).points, 0);

    let mut inventory = Inventory::new(cards.clone()).unwrap();
    let extra = card(0, 0, [0; 3], CardType::A);
    assert_eq!(
        inventory.acquire(&[extra], &[]),
        Err(CareerError::DiscardRequired { required: 1 })
    );
    assert_eq!(inventory.cards(), cards);
    inventory.acquire(&[extra], &[100]).unwrap();
    assert_eq!(inventory.cards(), cards);
    cards.push(extra);
    assert!(Inventory::new(cards.clone()).is_err());
    assert!(serde_json::from_str::<Inventory>(&serde_json::to_string(&cards).unwrap()).is_err());
}

#[test]
fn collector_rank_thresholds_match_source() {
    let reference = probes().collector;
    assert_eq!(reference.rank_thresholds.len(), 32);
    assert_eq!(reference.rank_titles.len(), 32);
    for (i, (&threshold, title)) in reference
        .rank_thresholds
        .iter()
        .zip(&reference.rank_titles)
        .enumerate()
    {
        let level = CollectorLevel::from_points(threshold);
        assert_eq!(
            (level.rank_number, level.rank),
            (i as u8 + 1, title.as_str())
        );
        if i > 0 {
            assert_eq!(
                CollectorLevel::from_points(threshold - 1).rank_number,
                i as u8
            );
        }
    }
    assert_eq!(CollectorLevel::from_points(1699).ps1_text_index(), 30);
    assert_eq!(
        CollectorLevel::from_points(1700).ps1_text_index(),
        reference.ps1_1700_text_index
    );
}

#[test]
fn real_v1_assets_deserialize_losslessly() {
    const CARDS: &str = include_str!("../../../assets/data/cards.v1.json");
    const WORLD: &str = include_str!("../../../assets/data/world.v1.json");
    const I18N: &str = include_str!("../../../assets/i18n/i18n.v1.json");
    let catalog: CardCatalog = serde_json::from_str(CARDS).unwrap();
    let world: WorldCatalog = serde_json::from_str(WORLD).unwrap();
    let i18n: I18nCatalog = serde_json::from_str(I18N).unwrap();
    assert_eq!(catalog.schema_version, 1);
    assert_eq!(world.schema_version, 1);
    assert_eq!(i18n.schema_version, 1);
    assert_eq!(catalog.cards.len(), 100);
    assert_eq!(i18n.locales.len(), 4);
    for (id, card) in catalog.cards.iter().enumerate() {
        assert_eq!(card.id, id as u8);
        assert_eq!(catalog.get(card.id), Some(card));
        assert!((1..=10).contains(&card.tier));
        assert!(matches!(card.base_type, CardType::P | CardType::M));
        assert!(card.default_atk <= card.max_atk);
        assert!(card.default_pdef <= card.max_pdef);
        assert!(card.default_mdef <= card.max_mdef);
        assert!(!card.slug.is_empty());
        assert!(card.sprite_key.starts_with("cards/"));
        assert!(card.sprite_key.ends_with(".px"));
        let instance = card.instantiate(Arrows(0));
        assert_eq!(instance.species_id, card.id);
        assert_eq!(
            [instance.atk, instance.pdef, instance.mdef],
            [card.default_atk, card.default_pdef, card.default_mdef]
        );
        for locale in ["zh-CN", "zh-TW", "en", "ja"] {
            assert!(i18n.get(locale, &format!("card.{}", card.slug)).is_some());
        }
    }
    assert!(
        world
            .regions
            .iter()
            .any(|region| region.id == world.start_region)
    );
    for id in world.starter_deck {
        assert!(catalog.get(id).is_some());
    }
    for region in &world.regions {
        for locale in ["zh-CN", "zh-TW", "en", "ja"] {
            assert!(i18n.get(locale, &region.name_key).is_some());
            for npc in &region.npcs {
                assert!(i18n.get(locale, &npc.name_key).is_some());
            }
        }
        for npc in &region.npcs {
            assert!(npc.card_pool.iter().all(|&id| catalog.get(id).is_some()));
        }
    }
    for (i, title) in probes().collector.rank_titles.iter().enumerate() {
        assert_eq!(
            i18n.get("en", &format!("collector.rank.{:02}", i + 1)),
            Some(title.as_str())
        );
    }
    assert_eq!(
        serde_json::to_value(&catalog).unwrap(),
        serde_json::from_str::<serde_json::Value>(CARDS).unwrap()
    );
    assert_eq!(
        serde_json::to_value(&world).unwrap(),
        serde_json::from_str::<serde_json::Value>(WORLD).unwrap()
    );
    assert_eq!(
        serde_json::to_value(&i18n).unwrap(),
        serde_json::from_str::<serde_json::Value>(I18N).unwrap()
    );
}

#[test]
fn perfect_settlement_grows_winner_and_transfers_five_atomically() {
    let fixture = matches()
        .matches
        .into_iter()
        .find(|f| f.id == "perfect")
        .unwrap();
    let state = play_complete(&fixture);
    let catalog: Vec<_> = (0..100).map(|id| species(id, 255)).collect();
    let settlement =
        MatchSettlement::new(&state, None, &catalog, &mut Mulberry32::new(42)).unwrap();
    let p = Owner::Player;
    let o = Owner::Opponent;
    assert_eq!(settlement.prizes().len(), 5);
    for card in settlement.grown_hand(p) {
        assert_eq!(card.atk + card.pdef + card.mdef, 1);
    }
    assert_eq!(settlement.grown_hand(o), &fixture.hands[1]);
    let mut owned = fixture.hands[0].to_vec();
    owned.resize(100, card(99, 0, [0; 3], CardType::P));
    let mut winner = Inventory::new(owned.clone()).unwrap();
    let mut loser = Inventory::new(fixture.hands[1].to_vec()).unwrap();
    let slots = [0, 1, 2, 3, 4];
    assert_eq!(
        winner.settle(p, slots, &settlement, &[]),
        Err(CareerError::DiscardRequired { required: 5 })
    );
    assert_eq!(winner.cards(), owned);
    winner
        .settle(p, slots, &settlement, &[95, 96, 97, 98, 99])
        .unwrap();
    loser.settle(o, slots, &settlement, &[]).unwrap();
    assert_eq!(winner.cards().len(), 100);
    assert_eq!(&winner.cards()[..5], settlement.grown_hand(p));
    assert_eq!(&winner.cards()[95..], settlement.grown_hand(o));
    assert!(loser.cards().is_empty());
}
