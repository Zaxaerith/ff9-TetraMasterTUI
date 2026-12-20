// SPDX-License-Identifier: GPL-3.0-only

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;
use tmt_core::career::{grow_card, upgrade_card_type};
use tmt_core::{
    AchievementId, AchievementProgress, AiLevelStatus, Arrows, BattleEvent, CaptureCause,
    CaptureEvent, CardCatalog, CardInstance, CardOrigin, CardPoolStatus, CardSpecies, CardType,
    CareerError, Cell, CoachingFeedback, CollectorLevel, DailyChallenge, DailyDate, Direction,
    HAND_SIZE, I18nCatalog, Inventory, MatchError, MatchEvent, MatchOutcome, MatchPhase,
    MatchSettlement, MatchState, MoveAction, Mulberry32, Owner, PS1_CARD_POOL_WEIGHTS,
    PuzzleCatalog, PuzzleDifficulty, PuzzleError, PuzzleGoal, PuzzlePlacement, PuzzlePosition,
    PuzzleSession, PuzzleStatus, ReplayAction, ReplayError, ReplayMetadata, ReplayPlayer,
    ReplayRecord, ReplayRecorder, TMPos, TutorialCatalog, TutorialInstruction, TutorialLesson,
    TutorialProgress, TutorialSession, TutorialStatus, VisibleCell, WorkshopDraft, WorkshopError,
    WorldCatalog, WorldRegion, attacker_win_probability, blocked_count, collector_level,
    effective_stats, roll_battle, verify_puzzle_solvable, verify_puzzle_solvable_with_budget,
};

const PROBES: &str = include_str!("../../../tests/differential/probes_rules.json");
const FIXTURES: &str = include_str!("../../../tests/differential/fixtures_ps1.json");
const MATCHES: &str = include_str!("../../../tests/differential/matches_deterministic.json");
const CARDS: &str = include_str!("../../../assets/data/cards.v1.json");
const WORLD: &str = include_str!("../../../assets/data/world.v1.json");
const I18N: &str = include_str!("../../../assets/i18n/i18n.v1.json");
const PUZZLES: &str = include_str!("../../../tests/differential/puzzles.v1.json");
const OFFICIAL_PUZZLES: &str = include_str!("../../../assets/data/puzzles.v1.json");
const OFFICIAL_TUTORIALS: &str = include_str!("../../../assets/data/tutorials.v1.json");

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
        rarity: 0,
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
    let catalog: CardCatalog = serde_json::from_str(CARDS).unwrap();
    let world: WorldCatalog = serde_json::from_str(WORLD).unwrap();
    let i18n: I18nCatalog = serde_json::from_str(I18N).unwrap();
    assert_eq!(catalog.schema_version, 1);
    assert_eq!(world.schema_version, 1);
    assert_eq!(i18n.schema_version, 1);
    assert_eq!(catalog.cards.len(), 100);
    assert_eq!(i18n.locales.len(), 4);
    assert!(
        catalog
            .stat_provenance
            .as_ref()
            .is_some_and(|source| !source.rarity_source.is_empty())
    );
    assert_eq!(catalog.get(97).unwrap().slug, "namingway");
    assert_eq!(catalog.get(99).unwrap().slug, "airship");
    let mut rarity_counts = [0; 7];
    for (id, card) in catalog.cards.iter().enumerate() {
        assert_eq!(card.id, id as u8);
        assert_eq!(catalog.get(card.id), Some(card));
        assert!((1..=10).contains(&card.tier));
        rarity_counts[usize::from(card.rarity)] += 1;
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
    assert_eq!(rarity_counts, [56, 14, 10, 8, 5, 2, 5]);
    assert_eq!(world.regions.len(), 14);
    for region in &world.regions {
        let anchor = region.map_anchor.expect("official region map anchor");
        assert!(anchor.x160 < 160 && anchor.y90 < 90);
        assert!(anchor.x96 < 96 && anchor.y54 < 54);
    }
    let mut legacy_region = serde_json::to_value(&world.regions[0]).unwrap();
    legacy_region.as_object_mut().unwrap().remove("map_anchor");
    let legacy: WorldRegion = serde_json::from_value(legacy_region.clone()).unwrap();
    assert!(legacy.map_anchor.is_none());
    assert_eq!(serde_json::to_value(legacy).unwrap(), legacy_region);
    assert_eq!(
        world
            .regions
            .iter()
            .map(|region| region.locations.len())
            .sum::<usize>(),
        46
    );
    assert_eq!(
        world
            .regions
            .iter()
            .map(|region| region.npcs.len())
            .sum::<usize>(),
        75
    );
    assert_eq!(world.progression.len(), 32);
    assert_eq!(world.card_pool_weights, PS1_CARD_POOL_WEIGHTS);
    assert_eq!(
        world
            .card_pool_weights
            .iter()
            .map(|&weight| u16::from(weight))
            .sum::<u16>(),
        256
    );
    assert_eq!(world.tournament.rounds.len(), 3);
    assert_eq!(
        world.tournament.rounds[1].opponent_ids,
        ["cardona_bishop", "mario"]
    );
    assert_eq!(world.region("memoria").unwrap().npcs.len(), 5);
    assert_eq!(
        world.npc("shopkeeper_eve").unwrap().ai_level_status,
        AiLevelStatus::FieldOpcodeVerified
    );
    assert_eq!(
        world.npc("defense_phantom").unwrap().card_pool_status,
        CardPoolStatus::SingleSpeciesDocumented
    );
    assert!(
        world
            .provenance
            .pool_status
            .contains_key("estimated_from_guide")
    );
    assert!(
        world
            .provenance
            .ai_level_status
            .contains_key("field_opcode_verified")
    );
    let mut progress = BTreeSet::from(["treno_round_1_won".to_owned()]);
    assert_eq!(
        world.tournament_opponent(2, &progress).unwrap().id,
        "cardona_bishop"
    );
    progress.insert("hippos_prize_seen".to_owned());
    assert_eq!(world.tournament_opponent(2, &progress).unwrap().id, "mario");

    let progress_ids: BTreeSet<_> = world
        .progression
        .iter()
        .map(|node| node.id.as_str())
        .collect();
    assert_eq!(progress_ids.len(), 32);
    for node in &world.progression {
        assert!((1..=4).contains(&node.disc));
        assert!(
            node.requires
                .iter()
                .all(|id| progress_ids.contains(id.as_str()))
        );
    }
    let english = &i18n.locales["en"];
    assert!(english.len() >= 413);
    for entries in i18n.locales.values() {
        assert!(entries.keys().eq(english.keys()));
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
        assert!(progress_ids.contains(region.unlock.as_str()));
        for locale in ["zh-CN", "zh-TW", "en", "ja"] {
            assert!(i18n.get(locale, &region.name_key).is_some());
            for location in &region.locations {
                assert!(i18n.get(locale, &location.name_key).is_some());
            }
            for npc in &region.npcs {
                assert!(i18n.get(locale, &npc.name_key).is_some());
                for line in npc.dialogue.values() {
                    assert!(i18n.get(locale, &line.i18n_key).is_some());
                }
            }
        }
        for npc in &region.npcs {
            assert!(
                region
                    .locations
                    .iter()
                    .any(|location| location.id == npc.location_id)
            );
            assert!(progress_ids.contains(npc.unlock.as_str()));
            assert!(npc.ai_level <= 3);
            assert_eq!(npc.card_pool.len(), 16);
            assert!(npc.card_pool.iter().all(|&id| catalog.get(id).is_some()));
        }
    }
    for locale in ["zh-CN", "zh-TW", "en", "ja"] {
        assert!(i18n.get(locale, &world.tournament.name_key).is_some());
        for node in &world.progression {
            assert!(i18n.get(locale, &node.name_key).is_some());
        }
        for line in world.dialogue.values() {
            assert!(i18n.get(locale, &line.i18n_key).is_some());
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
fn authored_endgames_verify_fixed_moves_and_exact_win_rate() {
    let catalog = PuzzleCatalog::from_json(PUZZLES).unwrap();
    let easy = catalog.get("last_arrow_capture").unwrap();
    let action = MoveAction::PlaceCard {
        hand_slot: 4,
        pos: 5,
    };
    let verification = verify_puzzle_solvable(easy).unwrap();
    assert!(verification.solvable);
    assert_eq!(verification.win_probability, 1.0);
    assert_eq!(verification.best_action, Some(action));
    let mut session = PuzzleSession::new(easy).unwrap();
    assert_eq!(session.status(), PuzzleStatus::InProgress);
    session.apply_action(action).unwrap();
    assert_eq!(session.status(), PuzzleStatus::Solved);
    assert_eq!(session.moves_used(), 1);
    assert!(session.apply_action(action).is_err());

    let chance = catalog.get("quarter_chance_battle").unwrap();
    let verification = verify_puzzle_solvable(chance).unwrap();
    assert!(verification.solvable);
    assert_eq!(verification.win_probability, 0.25);
    assert_eq!(verification.best_action, Some(action));
    assert_eq!(attacker_win_probability(2, 2), 0.25);
    assert_eq!(attacker_win_probability(0, 0), 0.0);
    assert_eq!(attacker_win_probability(4, 2), 0.625);
    let mut impossible = chance.clone();
    impossible.goal = PuzzleGoal::WinRate {
        min_basis_points: 2501,
    };
    assert!(!verify_puzzle_solvable(&impossible).unwrap().solvable);
    assert!(matches!(
        verify_puzzle_solvable_with_budget(chance, 0),
        Err(PuzzleError::SearchLimit)
    ));
}

#[test]
fn all_official_puzzles_deserialize_and_meet_their_solution_goals() {
    let catalog = PuzzleCatalog::from_json(OFFICIAL_PUZZLES).unwrap();
    let i18n: I18nCatalog = serde_json::from_str(I18N).unwrap();
    assert_eq!(catalog.schema_version, 1);
    assert_eq!(catalog.puzzles.len(), 16);
    assert_eq!(
        serde_json::to_value(&catalog).unwrap(),
        serde_json::from_str::<serde_json::Value>(OFFICIAL_PUZZLES).unwrap()
    );
    let mut difficulties = [0; 3];
    for puzzle in &catalog.puzzles {
        let difficulty = puzzle.difficulty.expect("official puzzle difficulty");
        difficulties[match difficulty {
            PuzzleDifficulty::Easy => 0,
            PuzzleDifficulty::Medium => 1,
            PuzzleDifficulty::Hard => 2,
        }] += 1;
        let hint = puzzle
            .hint_key
            .as_deref()
            .expect("official puzzle hint key");
        for locale in ["zh-CN", "zh-TW", "en", "ja"] {
            assert!(
                i18n.get(locale, &puzzle.name_key).is_some(),
                "{}: {locale}",
                puzzle.id
            );
            assert!(i18n.get(locale, hint).is_some(), "{}: {locale}", puzzle.id);
        }
        let verification =
            verify_puzzle_solvable(puzzle).unwrap_or_else(|error| panic!("{}: {error}", puzzle.id));
        assert!(
            verification.solvable,
            "{}: probability {} did not meet {:?}",
            puzzle.id, verification.win_probability, puzzle.goal
        );
        let action = verification
            .best_action
            .expect("official puzzle first action");
        assert!(
            puzzle.start().unwrap().legal_moves().contains(&action),
            "{}",
            puzzle.id
        );
    }
    assert_eq!(difficulties, [5, 7, 4]);
}

#[test]
fn workshop_edits_and_round_trips_portable_codes() {
    let catalog = PuzzleCatalog::from_json(PUZZLES).unwrap();
    let puzzle = catalog.get("last_arrow_capture").unwrap().clone();
    let mut workshop = WorkshopDraft::new(puzzle.clone());
    let origin = CardOrigin {
        owner: Owner::Opponent,
        hand_slot: 1,
    };
    workshop.return_card(origin).unwrap();
    assert!(matches!(
        workshop.place_card(origin, 10, Owner::Opponent),
        Err(WorkshopError::Position(10))
    ));
    workshop.place_card(origin, 6, Owner::Opponent).unwrap();
    workshop
        .set_card(
            origin,
            puzzle
                .position
                .placed
                .iter()
                .find(|placed| placed.origin == origin)
                .unwrap()
                .card,
        )
        .unwrap();
    assert!(matches!(
        workshop.set_blocked(5, true),
        Err(WorkshopError::TooManyBlocks)
    ));
    workshop.set_blocked(10, false).unwrap();
    workshop.set_blocked(10, true).unwrap();
    workshop.set_goal(PuzzleGoal::WinWithin { moves: 1 });
    assert_eq!(workshop.puzzle(), &puzzle);
    assert!(workshop.validate().unwrap().solvable);
    let code = workshop.export_code().unwrap();
    assert!(!code.contains('\n'));
    assert_eq!(WorkshopDraft::import_code(&code).unwrap(), workshop);
    assert!(WorkshopDraft::import_code("TMT-PUZZLE-1:GG").is_err());
}

#[test]
fn five_tutorial_lessons_use_real_battles_and_correct_wrong_moves() {
    let catalog = TutorialCatalog::from_json(OFFICIAL_TUTORIALS).unwrap();
    let i18n: I18nCatalog = serde_json::from_str(I18N).unwrap();
    assert_eq!(catalog.schema_version, 1);
    assert_eq!(catalog.lessons.len(), 5);
    assert_eq!(
        catalog
            .lessons
            .iter()
            .map(|lesson| lesson.steps.len())
            .sum::<usize>(),
        16
    );
    assert_eq!(
        serde_json::to_value(&catalog).unwrap(),
        serde_json::from_str::<serde_json::Value>(OFFICIAL_TUTORIALS).unwrap()
    );
    for lesson in &catalog.lessons {
        for locale in ["zh-CN", "zh-TW", "en", "ja"] {
            for key in [&lesson.name_key, &lesson.description_key] {
                assert!(i18n.get(locale, key).is_some(), "{locale}: {key}");
            }
            for exercise in &lesson.steps {
                for key in [
                    &exercise.prompt_key,
                    &exercise.illegal_action_key,
                    &exercise.success_key,
                ] {
                    assert!(i18n.get(locale, key).is_some(), "{locale}: {key}");
                }
                for allowed in &exercise.allowed_actions {
                    assert!(
                        i18n.get(locale, &allowed.feedback_key).is_some(),
                        "{locale}: {}",
                        allowed.feedback_key
                    );
                }
            }
        }
    }
    let mut progress = TutorialProgress::default();
    let mut saw_backlash = false;
    let mut saw_combo = false;
    let mut saw_choice = false;
    let mut attack_types = Vec::new();
    let mut completed_exercises = 0;
    let mut completed_actions = 0;
    for lesson in TutorialLesson::ALL {
        assert_eq!(progress.next_lesson(), Some(lesson));
        let mut session = catalog.session(lesson).unwrap();
        let embedded = TutorialSession::new(lesson);
        assert_eq!(embedded.definition(), session.definition());
        assert_eq!(embedded.state(), session.state());
        while session.status() != TutorialStatus::LessonComplete {
            if session.status() == TutorialStatus::ExerciseComplete {
                assert!(session.advance_exercise());
                continue;
            }
            let instruction = session.instruction().unwrap();
            let action = session.expected_action().unwrap();
            let allowed = session.current_allowed_action().unwrap();
            assert_eq!((allowed.instruction, allowed.action), (instruction, action));
            let before = session.state().clone();
            if let Some(wrong) = before
                .legal_moves()
                .into_iter()
                .find(|&other| other != action)
            {
                let feedback = session.apply_action(wrong);
                assert_eq!(feedback.feedback, CoachingFeedback::TryAgain(instruction));
                assert_eq!(session.state(), &before);
                assert!(!feedback.feedback.message().is_empty());
            }
            let result = session.apply_action(action);
            completed_actions += 1;
            if matches!(
                result.feedback,
                CoachingFeedback::ExerciseComplete | CoachingFeedback::LessonComplete
            ) {
                completed_exercises += 1;
            }
            if let TutorialInstruction::UseType(card_type) = instruction {
                let MoveAction::PlaceCard { hand_slot, .. } = action else {
                    unreachable!()
                };
                let card = before.hand(Owner::Player)[usize::from(hand_slot)].unwrap();
                assert_eq!(card.card_type, card_type);
                let defender = before.board()[6].occupied().unwrap().card;
                let expected = effective_stats(card, defender);
                assert!(result.events.iter().any(|event| matches!(event,
                    MatchEvent::Battle(battle) if (battle.atk_stat, battle.def_stat) == expected)));
                attack_types.push(card_type);
            }
            if instruction == TutorialInstruction::PlaceForMultipleTargets {
                saw_choice = matches!(
                    session.state().phase(),
                    MatchPhase::SelectBattleTarget { .. }
                );
            }
            for event in result.events {
                if let MatchEvent::Capture(capture) = event
                    && capture.cause == CaptureCause::Combo
                {
                    saw_backlash |= capture.to == Owner::Opponent;
                    saw_combo |= capture.to == Owner::Player;
                }
            }
        }
        assert!(progress.complete(&session));
    }
    assert_eq!(progress.next_lesson(), None);
    assert_eq!(completed_exercises, 16);
    assert_eq!(completed_actions, 18);
    assert_eq!(
        attack_types,
        [CardType::P, CardType::M, CardType::X, CardType::A]
    );
    assert!(saw_choice && saw_combo && saw_backlash);
}

#[test]
fn replay_records_seed_layout_actions_events_and_rematches() {
    let fixture = matches()
        .matches
        .into_iter()
        .find(|fixture| fixture.id == "perfect")
        .unwrap();
    let metadata = ReplayMetadata {
        label: "Perfect".into(),
        opponent_id: Some("mick".into()),
        date: None,
    };
    let record = ReplayRecord::with_layout(
        fixture.seed,
        fixture.hands,
        &fixture.blocked,
        fixture.first,
        metadata,
    )
    .unwrap();
    let mut recorder = ReplayRecorder::new(record).unwrap();
    for &action in &fixture.actions {
        recorder.apply_action(ReplayAction::Move(action)).unwrap();
    }
    let final_state = recorder.state().clone();
    assert_eq!(final_state, play_complete(&fixture));
    let record = recorder.into_record();
    let encoded = record.to_json().unwrap();
    assert_eq!(ReplayRecord::from_json(&encoded).unwrap(), record);
    let mut player = ReplayPlayer::new(record.clone()).unwrap();
    for step in &record.steps {
        assert_eq!(player.step_forward(), Some(step));
    }
    assert!(player.step_forward().is_none());
    assert_eq!(player.state(), &final_state);
    assert!(player.step_back().is_some());
    assert_eq!(player.seek(0).unwrap(), &record.initial_state().unwrap());
    assert!(player.step_back().is_none());
    let mut tampered = record;
    tampered.steps[0]
        .events
        .push(MatchEvent::Capture(CaptureEvent {
            pos: 0,
            from: Owner::Opponent,
            to: Owner::Player,
            cause: CaptureCause::ArrowCapture,
        }));
    assert!(matches!(
        ReplayPlayer::new(tampered),
        Err(ReplayError::EventMismatch(0))
    ));

    let draw = matches()
        .matches
        .into_iter()
        .find(|fixture| fixture.id == "draw")
        .unwrap();
    let random = ReplayRecord::new(draw.seed, draw.hands, ReplayMetadata::default());
    assert_eq!(
        random.initial_state().unwrap(),
        MatchState::new(draw.seed, draw.hands)
    );
    let mut recorder = ReplayRecorder::new(
        ReplayRecord::with_layout(
            draw.seed,
            draw.hands,
            &draw.blocked,
            draw.first,
            ReplayMetadata::default(),
        )
        .unwrap(),
    )
    .unwrap();
    for &action in &draw.actions {
        recorder.apply_action(ReplayAction::Move(action)).unwrap();
    }
    recorder.apply_action(ReplayAction::Rematch).unwrap();
    let rematch = recorder.state().clone();
    let mut player = ReplayPlayer::new(recorder.into_record()).unwrap();
    let end = player.record().steps.len();
    assert_eq!(player.seek(end).unwrap(), &rematch);
}

#[test]
fn date_seeded_daily_layout_decks_and_scoring_are_reproducible() {
    let cards: CardCatalog = serde_json::from_str(CARDS).unwrap();
    let world: WorldCatalog = serde_json::from_str(WORLD).unwrap();
    let date = "2028-02-29".parse::<DailyDate>().unwrap();
    assert_eq!(date.to_string(), "2028-02-29");
    assert!("2027-02-29".parse::<DailyDate>().is_err());
    let challenge = DailyChallenge::generate(date, &cards, &world).unwrap();
    assert_eq!(
        challenge,
        DailyChallenge::generate(date, &cards, &world).unwrap()
    );
    let different =
        DailyChallenge::generate("2028-03-01".parse().unwrap(), &cards, &world).unwrap();
    assert_ne!(challenge.setup.seed, different.setup.seed);
    assert!(world.npc(&challenge.opponent_id).is_some());
    let mut first = challenge.start().unwrap();
    let second = challenge.start().unwrap();
    assert_eq!(first.state(), second.state());
    assert!(first.score().is_none());
    while let Some(action) = first.state().legal_moves().first().copied() {
        first.apply_action(action).unwrap();
    }
    let score = first.score().unwrap();
    assert_eq!(score.points + score.opponent_points, 10);
    let final_state = first.state().clone();
    let mut replay = ReplayPlayer::new(first.into_replay()).unwrap();
    let end = replay.record().steps.len();
    assert_eq!(replay.seek(end).unwrap(), &final_state);
}

#[test]
fn achievements_track_promotions_single_combo_and_career_milestones() {
    let world: WorldCatalog = serde_json::from_str(WORLD).unwrap();
    let mut progress = AchievementProgress::default();
    let chain = fixtures()
        .cases
        .into_iter()
        .find(|fixture| fixture.id == "same_turn_two_promotions_change_defense_selection")
        .unwrap();
    let mut state =
        MatchState::with_layout(chain.seed, chain.hands, &chain.blocked, chain.first).unwrap();
    let events = run_actions(&mut state, &chain.actions);
    assert_eq!(
        progress.record_events(&state, &events),
        [AchievementId::FirstX, AchievementId::FirstA]
    );
    assert!(progress.record_events(&state, &events).is_empty());

    let mut hands = [[Some(card(0, 0, [0; 3], CardType::P)); HAND_SIZE]; 2];
    hands[0][3] = Some(card(98, 4, [128, 32, 32], CardType::P));
    hands[1][0] = Some(card(1, 85, [1; 3], CardType::P));
    let placed = [
        (Owner::Opponent, 0, 6),
        (Owner::Opponent, 1, 2),
        (Owner::Opponent, 2, 7),
        (Owner::Opponent, 3, 10),
        (Owner::Player, 0, 0),
        (Owner::Player, 1, 12),
        (Owner::Player, 2, 15),
    ]
    .into_iter()
    .map(|(owner, hand_slot, pos)| PuzzlePlacement {
        pos,
        origin: CardOrigin { owner, hand_slot },
        owner,
        card: hands[owner.index()][usize::from(hand_slot)].take().unwrap(),
    })
    .collect();
    let mut state = PuzzlePosition {
        seed: 42,
        first: Owner::Opponent,
        blocked: Vec::new(),
        placed,
        hands,
    }
    .start()
    .unwrap();
    let events = state.place_card(3, 5).unwrap();
    assert_eq!(
        progress.record_events(&state, &events),
        [AchievementId::ComboFour]
    );

    let fixture = matches()
        .matches
        .into_iter()
        .find(|fixture| fixture.id == "perfect")
        .unwrap();
    let perfect = play_complete(&fixture);
    assert_eq!(
        progress
            .record_match(&perfect, Some("attic_man_wake"), &world)
            .unwrap(),
        [AchievementId::FirstWin, AchievementId::FirstPerfect]
    );
    assert!(
        progress
            .record_match(&perfect, Some("mario"), &world)
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        progress
            .record_match(&perfect, Some("sailor_erin"), &world)
            .unwrap(),
        [AchievementId::TrenoChampion]
    );
    for npc in &world.region("memoria").unwrap().npcs {
        progress
            .record_match(&perfect, Some(&npc.id), &world)
            .unwrap();
    }
    assert!(progress.is_unlocked(AchievementId::PhantomMasters));
    assert_eq!(progress.defeated_phantoms().len(), 5);
    let inventory = Inventory::new(
        (0..100)
            .map(|id| card(id, id, [0; 3], CardType::A))
            .collect(),
    )
    .unwrap();
    assert_eq!(
        progress.record_inventory(&inventory),
        [AchievementId::FullCollection, AchievementId::TheCollector]
    );
    assert!(progress.record_inventory(&inventory).is_empty());
    assert_eq!(progress.unlocked().len(), AchievementId::ALL.len());
    assert_eq!(
        serde_json::from_str::<AchievementProgress>(&serde_json::to_string(&progress).unwrap())
            .unwrap(),
        progress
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

#[test]
fn tournament_losses_reset_streak_in_all_rounds_while_draws_preserve_progress() {
    let world: WorldCatalog = serde_json::from_str(WORLD).unwrap();
    let perfect_fixture = matches()
        .matches
        .into_iter()
        .find(|fixture| fixture.id == "perfect")
        .unwrap();
    let win_state = play_complete(&perfect_fixture);
    let draw_fixture = matches()
        .matches
        .into_iter()
        .find(|fixture| fixture.id == "draw")
        .unwrap();
    let draw_state = play_complete(&draw_fixture);

    // Construct a deterministic opponent victory (loss for Player).
    let filler = card(0, 0, [1; 3], CardType::P);
    let mut player_hand = [filler; HAND_SIZE];
    player_hand[0] = card(1, 0, [1; 3], CardType::P);
    let mut opp_hand = [filler; HAND_SIZE];
    opp_hand[0] = card(2, 0x04, [1; 3], CardType::P); // East arrow captures pos 1
    let mut loss_state =
        MatchState::with_layout(1, [player_hand, opp_hand], &[], Owner::Player).unwrap();
    loss_state.place_card(0, 1).unwrap();
    loss_state.place_card(0, 0).unwrap();
    for slot in 1..HAND_SIZE {
        let p_pos = (slot * 2 + 2) as u8;
        let o_pos = (slot * 2 + 3) as u8;
        loss_state.place_card(slot as u8, p_pos).unwrap();
        loss_state.place_card(slot as u8, o_pos).unwrap();
    }
    assert!(matches!(
        loss_state.phase(),
        MatchPhase::Finished(MatchOutcome::PrizePick {
            winner: Owner::Opponent,
            ..
        })
    ));

    let mut progress = AchievementProgress::default();
    // Round 1 (advance_on: Win): loss and draw keep streak at 0; win advances to 1.
    progress
        .record_match(&loss_state, Some("attic_man_wake"), &world)
        .unwrap();
    assert_eq!(progress.tournament_rounds_won(), 0);
    progress
        .record_match(&draw_state, Some("attic_man_wake"), &world)
        .unwrap();
    assert_eq!(progress.tournament_rounds_won(), 0);
    progress
        .record_match(&win_state, Some("attic_man_wake"), &world)
        .unwrap();
    assert_eq!(progress.tournament_rounds_won(), 1);

    // Round 2 (advance_on: Win): draw preserves 1; loss resets streak to 0.
    progress
        .record_match(&draw_state, Some("mario"), &world)
        .unwrap();
    assert_eq!(progress.tournament_rounds_won(), 1);
    progress
        .record_match(&loss_state, Some("mario"), &world)
        .unwrap();
    assert_eq!(progress.tournament_rounds_won(), 0);
    assert!(!progress.is_unlocked(AchievementId::TrenoChampion));

    // Re-climb Round 1 -> Round 2 -> Round 3 (advance_on: DecisiveResult).
    progress
        .record_match(&win_state, Some("attic_man_wake"), &world)
        .unwrap();
    progress
        .record_match(&win_state, Some("cardona_bishop"), &world)
        .unwrap();
    assert_eq!(progress.tournament_rounds_won(), 2);

    // Round 3: draw preserves 2; loss resets to 0.
    progress
        .record_match(&draw_state, Some("sailor_erin"), &world)
        .unwrap();
    assert_eq!(progress.tournament_rounds_won(), 2);
    progress
        .record_match(&loss_state, Some("sailor_erin"), &world)
        .unwrap();
    assert_eq!(progress.tournament_rounds_won(), 0);

    // Full 3-round sweep unlocks TrenoChampion.
    progress
        .record_match(&win_state, Some("attic_man_wake"), &world)
        .unwrap();
    progress
        .record_match(&win_state, Some("mario"), &world)
        .unwrap();
    let unlocked = progress
        .record_match(&win_state, Some("sailor_erin"), &world)
        .unwrap();
    assert_eq!(progress.tournament_rounds_won(), 3);
    assert_eq!(unlocked, [AchievementId::TrenoChampion]);
}
